use crate::{downloader::audio, runner::command, settings::Settings};
use std::path::Path;
use tokio::process::Command;
pub const TARGETS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "mp3", "m4a", "wav", "flac", "png", "jpg", "gif", "webp",
];
pub async fn duration(src: &Path) -> Option<f32> {
    let out = command("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(src)
        .output()
        .await
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|n| *n > 0.)
}
pub fn build(s: &Settings, src: &Path, dst: &Path) -> Command {
    let mut c = command("ffmpeg");
    c.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-protocol_whitelist",
        "file",
        "-i",
    ])
    .arg(src);
    let (crf, speed, rate, q, level) = match s.preset.as_str() {
        "High" => ("18", "slow", "320k", "2", "9"),
        "Medium" => ("23", "medium", "192k", "5", "5"),
        _ => ("28", "ultrafast", "128k", "9", "1"),
    };
    match s.target.as_str() {
        "png" | "jpg" | "webp" => {
            c.args(["-frames:v", "1", "-an"]);
            match s.target.as_str() {
                "png" => c.args(["-compression_level", level]),
                "jpg" => c.args(["-q:v", q]),
                _ => c.args([
                    "-quality",
                    match q {
                        "2" => "95",
                        "5" => "80",
                        _ => "60",
                    },
                ]),
            };
        }
        "gif" => {
            c.args([
                "-an",
                "-vf",
                match q {
                    "2" => "fps=24",
                    "5" => "fps=15",
                    _ => "fps=8",
                },
            ]);
        }
        f if audio(f) => {
            c.arg("-vn");
            match f {
                "mp3" | "m4a" => {
                    c.args(["-b:a", rate]);
                }
                "flac" => {
                    c.args(["-compression_level", level]);
                }
                _ => {}
            }
        }
        "webm" => {
            c.args([
                "-c:v",
                "libvpx-vp9",
                "-b:v",
                "0",
                "-crf",
                crf,
                "-cpu-used",
                match q {
                    "2" => "1",
                    "5" => "4",
                    _ => "8",
                },
                "-c:a",
                "libopus",
                "-b:a",
                if rate == "320k" { "256k" } else { rate },
            ]);
        }
        _ => {
            c.args([
                "-c:v",
                "libx264",
                "-preset",
                speed,
                "-crf",
                crf,
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                rate,
            ]);
        }
    }
    c.arg("-y").arg(dst);
    c
}

pub fn supports_size(target: &str) -> bool {
    matches!(target, "mp4" | "mov" | "mkv")
}
pub async fn compress(
    s: &Settings,
    src: &Path,
    dst: &Path,
    length: Option<f32>,
    temp: &Path,
) -> std::io::Result<Command> {
    let seconds = length.filter(|n| n.is_finite()).ok_or_else(|| {
        std::io::Error::other("Size targeting needs a video with a known duration.")
    })?;
    // Reserve container overhead and AAC audio, then budget the remaining bits for H.264.
    let total = (s.mb as f64 * 7600. / seconds as f64) as u32;
    let audio = (total / 6).clamp(64, 160);
    let bitrate = total.saturating_sub(audio).min(50000);
    if bitrate < 80 {
        return Err(std::io::Error::other(
            "Size too small for this duration. Increase the MB limit.",
        ));
    }
    let pass = |number: &str| {
        let mut c = command("ffmpeg");
        c.args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-y",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(src)
        .args([
            "-map",
            "0:v:0",
            "-vf",
            "pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-preset",
            match s.preset.as_str() {
                "High" => "slow",
                "Medium" => "medium",
                _ => "veryfast",
            },
            "-b:v",
            &format!("{bitrate}k"),
            "-pass",
            number,
            "-passlogfile",
        ])
        .arg(temp.join("pass"));
        c
    };
    let out = pass("1").args(["-an", "-f", "null", "-"]).output().await?;
    if !out.status.success() {
        return Err(std::io::Error::other(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let mut cmd = pass("2");
    cmd.args([
        "-map",
        "0:a:0?",
        "-c:a",
        "aac",
        "-b:a",
        &format!("{audio}k"),
        "-progress",
        "pipe:1",
        "-nostats",
    ])
    .arg(dst);
    Ok(cmd)
}
