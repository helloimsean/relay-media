use crate::{runner::command, settings::Settings};
use tokio::process::Command;
pub const FORMATS: &[&str] = &["mp4", "mkv", "webm", "mov", "mp3", "m4a", "wav", "flac"];
pub fn audio(f: &str) -> bool {
    matches!(f, "mp3" | "m4a" | "wav" | "flac")
}
pub const SITES: &[(&str, &[&str])] = &[
    (
        "YouTube",
        &["youtube.com", "youtu.be", "youtube-nocookie.com"],
    ),
    ("TikTok", &["tiktok.com"]),
    ("Instagram", &["instagram.com", "instagr.am"]),
    ("Facebook", &["facebook.com", "fb.watch", "fb.com"]),
    ("X / Twitter", &["twitter.com", "x.com"]),
    ("Reddit", &["reddit.com", "redd.it"]),
    ("Twitch", &["twitch.tv"]),
    ("Vimeo", &["vimeo.com"]),
    ("SoundCloud", &["soundcloud.com"]),
    ("Dailymotion", &["dailymotion.com", "dai.ly"]),
    ("Bandcamp", &["bandcamp.com"]),
    ("Pinterest", &["pinterest.com", "pin.it"]),
    ("Bilibili", &["bilibili.com", "b23.tv"]),
    ("Rumble", &["rumble.com"]),
    ("Kick", &["kick.com"]),
    ("Streamable", &["streamable.com"]),
    ("Bluesky", &["bsky.app"]),
    ("Snapchat Spotlight", &["snapchat.com"]),
    ("Tumblr", &["tumblr.com"]),
    ("Newgrounds", &["newgrounds.com"]),
    ("Internet Archive", &["archive.org"]),
    ("Imgur", &["imgur.com"]),
    ("Mixcloud", &["mixcloud.com"]),
    ("VK", &["vk.com", "vkvideo.ru"]),
    ("Odysee", &["odysee.com"]),
    ("Bitchute", &["bitchute.com"]),
    ("BBC", &["bbc.co.uk", "bbc.com"]),
    ("TED", &["ted.com"]),
    ("PeerTube", &["peertube.tv"]),
    ("Google Drive", &["drive.google.com"]),
    ("Dropbox", &["dropbox.com"]),
];
pub fn domain(host: &str, root: &str) -> bool {
    host == root || host.strip_suffix(root).is_some_and(|s| s.ends_with('.'))
}
pub fn normalize(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    let u = if s
        .split_once("://")
        .is_some_and(|(scheme, _)| scheme.bytes().all(|c| c.is_ascii_alphabetic()))
    {
        url::Url::parse(s)
    } else {
        url::Url::parse(&format!("https://{s}"))
    }
    .ok()?;
    if !matches!(u.scheme(), "https" | "http")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.path() == "/"
    {
        return None;
    }
    let host = u.host_str()?;
    let known = SITES
        .iter()
        .any(|(_, roots)| roots.iter().any(|root| domain(host, root)));
    let direct = u.path().rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "mp4"
                | "mp3"
                | "wav"
                | "mov"
                | "webm"
                | "ogg"
                | "flac"
                | "m4a"
                | "mkv"
                | "m3u8"
                | "mpd"
                | "aac"
                | "opus"
                | "avi"
        )
    });
    if known || (direct && host.contains('.')) {
        Some(u.into())
    } else {
        None
    }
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
    assert_eq!(
        normalize("www.youtube.com/watch?v=1").as_deref(),
        Some("https://www.youtube.com/watch?v=1")
    );
    assert_eq!(
        normalize("youtu.be/abc").as_deref(),
        Some("https://youtu.be/abc")
    );
    for invalid in [
        "garbage",
        "roblox.com/lorem",
        "www.youtube.com.bad.org/watch",
        "eviltiktok.com/photo/1",
        "http://youtube.com",
        "https://foo.com/?v=.mp4",
        "random text",
    ] {
        assert!(normalize(invalid).is_none());
    }
    assert!(normalize("file:///a").is_none());
    assert!(normalize("https://user:password@youtube.com/video").is_none());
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
