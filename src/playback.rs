use crate::{crop::Media, runner::command};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    io,
    path::Path,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};
use tokio::{io::AsyncReadExt, sync::mpsc, task::JoinHandle};

const FPS: f64 = 30.;
type Blocks = mpsc::Receiver<Vec<u8>>;
struct Decoder {
    blocks: Blocks,
    worker: Worker,
}
struct Worker {
    task: JoinHandle<()>,
    failed: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.task.abort();
    }
}

// Separate bounded pipes let the device callback consume audio without waiting for UI paints.
fn decode(path: &Path, start: f64, args: &[&str], bytes: usize, capacity: usize) -> Decoder {
    let mut cmd = command("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file",
        "-ss",
        &start.to_string(),
        "-i",
    ])
    .arg(path)
    .args(args)
    .arg("pipe:1")
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    let (tx, blocks) = mpsc::channel(capacity);
    let run = async move {
        let mut child = cmd.spawn()?;
        let mut pipe = child.stdout.take().unwrap();
        loop {
            let mut block = vec![0; bytes];
            let mut n = 0;
            while n < bytes {
                let read = pipe.read(&mut block[n..]).await?;
                if read == 0 {
                    break;
                }
                n += read;
            }
            if n > 0 {
                block.truncate(n);
                if tx.send(block).await.is_err() {
                    return Ok(());
                }
            }
            if n < bytes {
                break;
            }
        }
        if !child.wait().await?.success() {
            return Err(io::Error::other("Preview decoding failed."));
        }
        Ok(())
    };
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();
    let task = tokio::spawn(async move {
        if run.await.is_err() {
            flag.store(true, Relaxed);
        }
    });
    Decoder {
        blocks,
        worker: Worker { task, failed },
    }
}

#[derive(Default)]
struct Clock {
    failed: AtomicBool,
    samples: AtomicU64,
    volume: AtomicU8,
}
struct Audio {
    stream: cpal::Stream,
    worker: Worker,
    clock: Arc<Clock>,
    rate: f64,
}
impl Audio {
    fn open(path: &Path, start: f64, volume: u8) -> Result<Self, Box<dyn std::error::Error>> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output")?;
        let config = device.default_output_config()?;
        let hz = config.sample_rate().0;
        let channels = config.channels();
        let rate = hz as f64 * channels as f64;
        let Decoder { blocks, worker } = audio_decoder(path, start, hz, channels);
        let clock = Arc::new(Clock::default());
        clock.volume.store(volume, Relaxed);
        let settings = config.config();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => output::<f32>(&device, &settings, blocks, clock.clone()),
            cpal::SampleFormat::I16 => output::<i16>(&device, &settings, blocks, clock.clone()),
            cpal::SampleFormat::U16 => output::<u16>(&device, &settings, blocks, clock.clone()),
            _ => return Err("Unsupported audio output".into()),
        }?;
        Ok(Self {
            stream,
            worker,
            clock,
            rate,
        })
    }
}
fn audio_decoder(path: &Path, start: f64, hz: u32, channels: u16) -> Decoder {
    decode(
        path,
        start,
        &[
            "-map",
            "0:a:0",
            "-af",
            "aresample=async=1:first_pts=0",
            "-ar",
            &hz.to_string(),
            "-ac",
            &channels.to_string(),
            "-f",
            "f32le",
        ],
        (hz as usize / 100) * channels as usize * 4,
        25,
    )
}
fn output<T: cpal::SizedSample + cpal::FromSample<f32>>(
    device: &cpal::Device,
    settings: &cpal::StreamConfig,
    mut blocks: Blocks,
    clock: Arc<Clock>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    let error = clock.clone();
    let mut block = Vec::new();
    let mut offset = 0;
    device.build_output_stream(
        settings,
        move |out: &mut [T], _| {
            out.fill(T::EQUILIBRIUM);
            let gain = clock.volume.load(Relaxed) as f32 / 100.;
            let mut consumed = 0;
            for sample in out.iter_mut() {
                if offset + 4 > block.len() {
                    match blocks.try_recv() {
                        Ok(next) => {
                            block = next;
                            offset = 0;
                        }
                        Err(mpsc::error::TryRecvError::Empty) => break,
                        // A shorter soundtrack leaves silence under the remaining video.
                        Err(_) => {
                            consumed = out.len();
                            break;
                        }
                    }
                }
                *sample = T::from_sample(
                    f32::from_le_bytes(block[offset..offset + 4].try_into().unwrap()) * gain,
                );
                offset += 4;
                consumed += 1;
            }
            clock.samples.fetch_add(consumed as u64, Relaxed);
        },
        move |_| error.failed.store(true, Relaxed),
        None,
    )
}
pub struct Player {
    video: Decoder,
    audio: Option<Audio>,
    start: f64,
    started: Option<Instant>,
    next: u64,
    bytes: usize,
}
impl Player {
    pub fn new(path: &Path, media: &Media, start: f64, volume: u8, warning: &mut String) -> Self {
        warning.clear();
        let [w, h] = media.preview;
        let bytes = w * h * 4;
        let video = decode(
            path,
            start,
            &[
                "-map",
                "0:V:0",
                "-vf",
                &format!("fps={FPS}:start_time=0:round=up,scale={w}:{h}"),
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
            ],
            bytes,
            3,
        );
        let audio = if media.audio {
            Audio::open(path, start, volume)
                .map_err(|e| *warning = format!("Audio unavailable · {e}"))
                .ok()
        } else {
            None
        };
        Self {
            video,
            audio,
            start,
            started: None,
            next: 0,
            bytes,
        }
    }
    pub fn tick(&mut self, position: &mut f64, volume: u8) -> io::Result<Option<Vec<u8>>> {
        if self.video.worker.failed.load(Relaxed)
            || self
                .audio
                .as_ref()
                .is_some_and(|a| a.worker.failed.load(Relaxed))
        {
            return Err(io::Error::other("Preview decoding failed."));
        }
        if let Some(t) = self.started {
            let elapsed = if let Some(a) = &self.audio {
                a.clock.volume.store(volume, Relaxed);
                if a.clock.failed.load(Relaxed) {
                    return Err(io::Error::other("Audio device disconnected."));
                }
                a.clock.samples.load(Relaxed) as f64 / a.rate
            } else {
                t.elapsed().as_secs_f64()
            };
            *position = self.start + elapsed;
        }
        let mut frame = None;
        while self.next as f64 <= (*position - self.start) * FPS {
            match self.video.blocks.try_recv() {
                Ok(data) if data.len() == self.bytes => {
                    if self.started.is_none() {
                        if let Some(a) = &self.audio {
                            a.stream.play().map_err(io::Error::other)?;
                        }
                        self.started = Some(Instant::now());
                    }
                    frame = Some(data);
                    self.next += 1;
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(_) if self.next > 0 => break,
                _ => return Err(io::Error::other("Cannot play this video.")),
            }
        }
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn clip(dir: &Path, audio: bool) -> std::path::PathBuf {
        let path = dir.join("playback test.mp4");
        let mut cmd = command("ffmpeg");
        cmd.args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=96x128:rate=30",
        ]);
        if audio {
            cmd.args(["-f", "lavfi", "-i", "sine=frequency=440", "-c:a", "aac"]);
        }
        assert!(
            cmd.args(["-t", "1.5", "-c:v", "libx264"])
                .arg(&path)
                .status()
                .await
                .unwrap()
                .success()
        );
        path
    }
    async fn check_player(path: &Path, audio: bool) {
        let media = crate::crop::inspect(path).await.unwrap();
        assert_eq!(media.audio, audio);
        assert_eq!(media.duration, 1.5);
        let mut warning = String::new();
        let mut pos = 0.5;
        let mut player = Player::new(path, &media, pos, 0, &mut warning);
        assert!(warning.is_empty(), "{warning}");
        let mut frames = 0;
        let mut last = vec![];
        let start = Instant::now();
        while pos < 1.25 {
            assert!(start.elapsed().as_secs() < 6);
            if let Some(bytes) = player.tick(&mut pos, 0).unwrap() {
                if last != bytes {
                    frames += 1;
                }
                last = bytes;
            }
            tokio::time::sleep(std::time::Duration::from_millis(8)).await;
        }
        assert!(frames >= 10, "{frames} different frames");
    }

    #[tokio::test]
    #[ignore = "requires FFmpeg and FFprobe"]
    async fn preview_streams() {
        let dir = tempfile::tempdir().unwrap();
        let path = clip(dir.path(), true).await;
        assert!(crate::crop::inspect(&path).await.unwrap().audio);
        let mut decoder = audio_decoder(&path, 0.5, 48000, 2);
        let mut samples = vec![];
        while let Some(block) = decoder.blocks.recv().await {
            samples.extend(
                block
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| f32::from_le_bytes(*b)),
            );
        }
        assert!(
            (95000..100000).contains(&samples.len()),
            "{}",
            samples.len()
        );
        assert!(samples.iter().any(|s| s.abs() > 0.05));
        let silent = tempfile::tempdir().unwrap();
        check_player(&clip(silent.path(), false).await, false).await;
    }
    #[tokio::test]
    #[ignore = "requires FFmpeg, FFprobe and a default audio device"]
    async fn preview_device_clock() {
        let dir = tempfile::tempdir().unwrap();
        check_player(&clip(dir.path(), true).await, true).await;
    }
}
