use crate::runner::command;
use std::{io, path::Path};
use tokio::process::Command;
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Debug, PartialEq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}
pub struct Media {
    pub size: [u32; 2],
    pub seconds: u32,
    pub duration: f64,
    pub audio: bool,
    pub preview: [usize; 2],
}
pub async fn inspect(path: &Path) -> io::Result<Media> {
    let out=command("ffprobe").args(["-v","error","-protocol_whitelist","file","-show_entries","stream=codec_type,width,height,nb_frames,duration:stream_disposition=attached_pic,still_image,timed_thumbnails:stream_side_data=rotation:format=format_name,duration","-of","json","-i"]).arg(path).output().await?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let streams = v["streams"]
        .as_array()
        .ok_or_else(|| io::Error::other("Cannot read media streams."))?;
    let audio = streams.iter().any(|s| s["codec_type"] == "audio");
    let stream = streams
        .iter()
        .find(|s| {
            s["codec_type"] == "video"
                && ["attached_pic", "still_image", "timed_thumbnails"]
                    .iter()
                    .all(|k| s["disposition"][*k] != 1)
        })
        .ok_or_else(|| io::Error::other("Choose a readable image or video."))?;
    let dim = |key: &str| {
        stream[key]
            .as_u64()
            .filter(|d| (1..=65536).contains(d))
            .map(|d| d as u32)
            .ok_or_else(|| io::Error::other("Choose a readable image or video."))
    };
    let mut size = [dim("width")?, dim("height")?];
    if stream["side_data_list"].as_array().is_some_and(|a| {
        a.iter()
            .any(|s| s["rotation"].as_i64().unwrap_or(0) % 180 != 0)
    }) {
        size.swap(0, 1);
    }
    let format = &v["format"];
    let kind = format["format_name"].as_str().unwrap_or_default();
    let duration = stream["duration"]
        .as_str()
        .or_else(|| format["duration"].as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or_default();
    let still = kind.ends_with("_pipe")
        || kind.starts_with("image2")
        || stream["nb_frames"] == "1"
        || (matches!(kind, "gif" | "webp" | "apng") && duration == 0.);
    let seconds = if still {
        0
    } else if duration > 0. && duration.is_finite() {
        duration.ceil() as u32
    } else {
        return Err(io::Error::other("Cannot determine video length."));
    };
    let scale = (1280. / size[0] as f32).min(800. / size[1] as f32).min(1.);
    Ok(Media {
        size,
        seconds,
        duration,
        audio,
        preview: size.map(|n| (n as f32 * scale).round().max(1.) as usize),
    })
}
pub const THUMB: [usize; 2] = [96, 60];
pub async fn frames(
    path: &Path,
    start: impl Into<f64>,
    size: [usize; 2],
    count: usize,
) -> io::Result<Vec<u8>> {
    let mut c = command("ffmpeg");
    c.args(["-v", "error", "-protocol_whitelist", "file"]);
    let start = start.into();
    if start > 0. {
        c.args(["-ss", &start.to_string()]);
    }
    let [w, h] = size;
    let filter = if count > 1 {
        format!("fps=1:round=up,scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
    } else {
        format!("scale={w}:{h}")
    };
    let out = c
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:V:0",
            "-frames:v",
            &count.to_string(),
            "-vf",
            &filter,
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "pipe:1",
        ])
        .output()
        .await?;
    if !out.status.success() || out.stdout.len() < w * h * 4 {
        return Err(io::Error::other("Cannot decode this frame."));
    }
    Ok(out.stdout)
}
pub fn encode(src: &Path, dst: &Path, a: Area, target: &str) -> io::Result<Command> {
    let mut c = command("ffmpeg");
    let filter = format!("crop={}:{}:{}:{}:exact=1", a.w, a.h, a.x, a.y);
    c.args([
        "-v",
        "error",
        "-progress",
        "pipe:1",
        "-nostats",
        "-protocol_whitelist",
        "file",
        "-i",
    ])
    .arg(src)
    .args(["-map", "0:V:0", "-vf", &filter]);
    match target {
        "mp4" => {
            c.args([
                "-map",
                "0:a:0?",
                "-c:v",
                "libx264",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-movflags",
                "+faststart",
            ]);
        }
        "png" => {
            c.args(["-frames:v", "1", "-c:v", "png", "-update", "1"]);
        }
        _ => return Err(io::Error::other("Invalid crop format")),
    }
    c.arg("-y").arg(dst);
    Ok(c)
}
