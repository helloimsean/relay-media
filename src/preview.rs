use crate::runner::command;
use serde_json::Value;
use std::{io, process::Stdio};
use tokio::io::AsyncReadExt;
pub struct Preview {
    pub title: String,
    pub detail: String,
    pub rgba: Option<Vec<u8>>,
}
pub async fn fetch(url: &str) -> io::Result<Preview> {
    let dir = tempfile::tempdir()?;
    let mut child = command("yt-dlp")
        .args([
            "--ignore-config",
            "--no-playlist",
            "--playlist-items",
            "1",
            "--no-warnings",
            "--skip-download",
            "--no-simulate",
            "--write-thumbnail",
            "--socket-timeout",
            "8",
            "--retries",
            "1",
            "--encoding",
            "utf-8",
            "--print",
            "video:%(.{title,channel,uploader,duration,height,filesize,filesize_approx})j",
            "-P",
        ])
        .arg(dir.path())
        .args(["-o", "preview.%(ext)s", "--", url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Keep only the display fields. Never retain the full extractor response or signed media URLs.
    const MAX_METADATA: u64 = 128 * 1024;
    let mut bytes = Vec::new();
    let mut errors = child.stderr.take().unwrap();
    let mut stdout = child.stdout.take().unwrap().take(MAX_METADATA + 1);
    let diagnostics = async {
        let mut buf = [0; 4096];
        let mut log = Vec::new();
        loop {
            let n = errors.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            log.extend_from_slice(&buf[..n]);
            if log.len() > 16384 {
                log.drain(..log.len() - 16384);
            }
        }
        Ok::<_, io::Error>(log)
    };
    let read_metadata = async {
        stdout.read_to_end(&mut bytes).await?;
        if bytes.len() as u64 > MAX_METADATA {
            return Err(io::Error::other("Preview metadata too large"));
        }
        Ok::<_, io::Error>(())
    };
    let (_, log) = tokio::try_join!(read_metadata, diagnostics)?;
    if bytes.is_empty()
        && String::from_utf8_lossy(&log)
            .lines()
            .any(|l| l.starts_with("ERROR:") && l.contains("Unsupported URL:"))
    {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Unsupported URL",
        ));
    }

    child.wait().await?;
    let v: Value =
        serde_json::from_slice(&bytes).map_err(|_| io::Error::other("Metadata unavailable"))?;
    let title = v["title"]
        .as_str()
        .ok_or_else(|| io::Error::other("No title"))?
        .to_string();
    let mut info = vec![];
    if let Some(author) = v["channel"].as_str().or(v["uploader"].as_str()) {
        info.push(author.to_owned())
    }
    if let Some(d) = v["duration"].as_f64() {
        let n = d as u64;
        info.push(format!("{}:{:02}", n / 60, n % 60))
    }
    if let Some(h) = v["height"].as_u64() {
        info.push(format!("{h}p"))
    }
    if let Some(size) = v["filesize"].as_f64().or(v["filesize_approx"].as_f64()) {
        info.push(format!("~{:.1} MB source", size / 1e6))
    }
    let mut rgba = None;
    if let Some(file) = std::fs::read_dir(dir.path())?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            matches!(
                p.extension().and_then(|s| s.to_str()),
                Some("jpg" | "png" | "webp" | "jpeg" | "avif")
            )
        })
    {
        let frame = command("ffmpeg")
            .args(["-v", "error", "-protocol_whitelist", "file", "-i"])
            .arg(file)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=240:136:force_original_aspect_ratio=increase,crop=240:136",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "pipe:1",
            ])
            .output()
            .await?;
        if frame.stdout.len() == 240 * 136 * 4 {
            rgba = Some(frame.stdout);
        }
    }
    Ok(Preview {
        title,
        detail: info.join("   ·   "),
        rgba,
    })
}
