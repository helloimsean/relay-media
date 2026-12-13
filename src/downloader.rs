use crate::{runner::command, settings::Settings};
use tokio::process::Command;
pub const FORMATS: &[&str] = &["mp4", "mkv", "webm", "mov", "mp3", "m4a", "wav", "flac"];
pub fn audio(f: &str) -> bool {
    matches!(f, "mp3" | "m4a" | "wav" | "flac")
}
pub fn valid(s: &str) -> bool {
    !s.trim().contains(char::is_whitespace)
        && url::Url::parse(s.trim()).is_ok_and(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.host().is_some()
                && u.username().is_empty()
                && u.password().is_none()
        })
}
pub fn build(s: &Settings, url: &str, dir: &std::path::Path) -> Command {
    let mut c = command("yt-dlp");
    // yt-dlp launches its own postprocessor, sometimes from a shortcut's working directory.
    if let Some(ffmpeg) = crate::runner::adjacent_tool("ffmpeg") {
        c.arg("--ffmpeg-location").arg(ffmpeg);
    }
    c.args([
        "--ignore-config",
        "--no-playlist",
        "--playlist-items",
        "1",
        "--no-overwrites",
        "--no-simulate",
        "--print",
        "after_move:relay-path|%(filepath)s",
        "--newline",
        "--progress",
        "--no-color",
        "--encoding",
        "utf-8",
        "--progress-template",
        "download:relay|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
        "-P",
    ])
    .arg(dir)
    .args(["-o", "%(title).150B [%(id)s].%(ext)s"]);
    if audio(&s.format) {
        c.args([
            "-f",
            "ba/b",
            "-x",
            "--audio-format",
            &s.format,
            "--audio-quality",
            &format!("{}K", s.rate),
        ]);
    } else {
        let cap = match s.quality.as_str() {
            "Best" => String::new(),
            "4K" => "[height<=2160]".into(),
            q => format!("[height<={}]", q.trim_end_matches('p')),
        };
        c.args([
            "-f",
            &format!("bv{cap}+ba/b{cap}"),
            "--recode-video",
            &s.format,
        ]);
    }
    c.args(["--", url.trim()]);
    c
}
pub fn progress(line: &str) -> Option<(f32, String)> {
    let mut it = line.strip_prefix("relay|")?.split('|');
    let pct = it
        .next()?
        .trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()?;
    Some((
        pct / 100.,
        format!("{}   ·   ETA {}", it.next()?.trim(), it.next()?.trim()),
    ))
}
#[test]
fn parse() {
    assert!(valid("https://example.org/watch?v=1"));
    assert!(!valid("file:///a"));
    assert!(!valid("https://user:password@example.org/video"));
    assert_eq!(progress("relay| 25.0%| 2MiB/s|00:03").unwrap().0, 0.25);
}
