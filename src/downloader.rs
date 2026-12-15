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
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Clip {
    pub start: u32,
    pub end: Option<u32>,
}
fn seconds(time: &str) -> Option<u32> {
    let parts: Vec<_> = time.trim().split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0u32;
    for (i, p) in parts.iter().enumerate() {
        if !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = p.parse::<u32>().ok()?;
        if i > 0 && n >= 60 {
            return None;
        }
        total = total.checked_mul(60)?.checked_add(n)?;
    }
    Some(total)
}
impl Clip {
    pub fn parse(start: &str, end: &str) -> Option<Self> {
        let start = if start.trim().is_empty() {
            0
        } else {
            seconds(start)?
        };
        let end = if end.trim().is_empty() {
            None
        } else {
            Some(seconds(end)?)
        };
        (end.map_or(start > 0, |e| e > start)).then_some(Self { start, end })
    }
    pub fn range(self) -> String {
        format!(
            "{}-{}",
            self.start,
            self.end.map_or_else(|| "inf".into(), |e| e.to_string())
        )
    }
}
pub fn build(s: &Settings, url: &str, dir: &std::path::Path, clip: Option<Clip>) -> Command {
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
    .arg(dir);
    if let Some(clip) = clip {
        let range = clip.range();
        c.args([
            "--download-sections",
            &format!("*{range}"),
            "--force-keyframes-at-cuts",
            "-o",
            &format!("%(title).130B [%(id)s] [{range}].%(ext)s"),
        ]);
    } else {
        c.args(["-o", "%(title).150B [%(id)s].%(ext)s"]);
    }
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

#[test]
fn clip_ranges() {
    assert_eq!(Clip::parse("1:02:03", "").unwrap().range(), "3723-inf");
    assert_eq!(Clip::parse("", "1:04").unwrap().range(), "0-64");
    for (start, end) in [
        ("", ""),
        ("1:60", ""),
        ("5", "4"),
        ("10", "10"),
        ("-3", "5"),
        ("0:", ""),
        ("4294967295:00", ""),
    ] {
        assert!(Clip::parse(start, end).is_none());
    }
}
