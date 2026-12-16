use crate::{downloader::domain, runner::command};
use serde_json::Value;
use std::{
    io::{self, Read},
    path::{Path, PathBuf},
    time::Duration,
};
use url::Url;

pub const FORMATS: &[&str] = &["jpg", "png", "webp"];
pub const SIZE: [usize; 2] = [112, 132];
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Selection {
    pub id: String,
    pub slides: Vec<usize>,
    pub format: String,
    pub audio: bool,
}
pub struct Gallery {
    pub id: String,
    pub images: Vec<Vec<String>>,
    pub audio: Option<String>,
}
fn tiktok(url: &Url) -> bool {
    url.host_str().is_some_and(|h| domain(h, "tiktok.com"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
}
fn short(u: &Url) -> bool {
    matches!(u.host_str(), Some("vm.tiktok.com" | "vt.tiktok.com")) || u.path().starts_with("/t/")
}
fn post_id(u: &Url) -> Option<&str> {
    let (path, id) = u.path().trim_end_matches('/').rsplit_once('/')?;
    ((path.ends_with("/photo") || path.ends_with("/video"))
        && (10..=22).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_digit()))
    .then_some(id)
}
pub fn candidate(input: &str) -> bool {
    Url::parse(input).is_ok_and(|u| tiktok(&u) && (short(&u) || post_id(&u).is_some()))
}
pub fn photo(input: &str) -> bool {
    Url::parse(input).is_ok_and(|u| tiktok(&u) && (short(&u) || u.path().contains("/photo/")))
}
fn agent() -> ureq::Agent {
    const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .user_agent(USER_AGENT)
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into()
}
fn unavailable() -> io::Error {
    io::Error::other("TikTok did not return this post. Try the public photo link again.")
}
fn parse(html: &str, id: &str) -> io::Result<Option<Gallery>> {
    let json = html
        .split_once("__UNIVERSAL_DATA_FOR_REHYDRATION__")
        .and_then(|(_, s)| s.split_once('>'))
        .and_then(|(_, s)| s.split_once("</script>"))
        .ok_or_else(unavailable)?
        .0;
    let data: Value = serde_json::from_str(json).map_err(|_| unavailable())?;
    let item = &data["__DEFAULT_SCOPE__"]["webapp.video-detail"]["itemInfo"]["itemStruct"];
    if item["id"] != id {
        return Err(unavailable());
    }
    if item["imagePost"].is_null() {
        return Ok(None);
    }
    let list = item["imagePost"]["images"]
        .as_array()
        .filter(|l| (1..=100).contains(&l.len()))
        .ok_or_else(unavailable)?;
    let mut images = Vec::new();
    for image in list {
        let urls = image["imageURL"]["urlList"]
            .as_array()
            .ok_or_else(unavailable)?
            .iter()
            .filter_map(Value::as_str)
            .take(3)
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if urls.is_empty() {
            return Err(unavailable());
        }
        images.push(urls);
    }
    let audio = item["music"]["playUrl"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(Some(Gallery {
        id: id.to_owned(),
        images,
        audio,
    }))
}
fn lookup(input: String) -> io::Result<Option<Gallery>> {
    let mut url = Url::parse(&input).map_err(|_| unavailable())?;
    if !tiktok(&url) {
        return Err(unavailable());
    }
    url.set_scheme("https").map_err(|_| unavailable())?;
    let agent = agent();
    for _ in 0..4 {
        if !short(&url) {
            break;
        }
        let r = agent.get(url.as_str()).call().map_err(|_| unavailable())?;
        let next = r
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(unavailable)?;
        url = url.join(next).map_err(|_| unavailable())?;
        if !tiktok(&url) {
            return Err(unavailable());
        }
    }
    let id = post_id(&url).ok_or_else(unavailable)?.to_owned();
    let path = url.path().replace("/photo/", "/video/");
    let mut response = agent
        .get(format!("https://www.tiktok.com{path}"))
        .call()
        .map_err(|_| unavailable())?;
    let html = response
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_string()
        .map_err(|_| unavailable())?;
    parse(&html, &id)
}
pub async fn inspect(input: String) -> io::Result<Option<Gallery>> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let permit = LIMIT.acquire().await.unwrap();
    tokio::task::spawn_blocking(move || {
        let _guard = permit;
        lookup(input)
    })
    .await?
}
fn asset(url: &str) -> io::Result<Vec<u8>> {
    let u = Url::parse(url).map_err(|_| unavailable())?;
    if !u.host_str().is_some_and(|h| {
        [
            "tiktokcdn.com",
            "tiktokcdn-us.com",
            "tiktokcdn-eu.com",
            "tiktok.com",
            "tiktokv.com",
            "byteoversea.com",
            "ibytedtos.com",
            "muscdn.com",
        ]
        .iter()
        .any(|d| domain(h, d))
    }) {
        return Err(unavailable());
    }
    let mut response = agent()
        .get(url)
        .header("Referer", "https://www.tiktok.com/")
        .call()
        .map_err(|_| unavailable())?;
    if !response.status().is_success() {
        return Err(unavailable());
    }
    let mut bytes = Vec::new();
    const LIMIT: u64 = 32 * 1024 * 1024;
    response
        .body_mut()
        .as_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT || bytes.is_empty() {
        return Err(unavailable());
    }
    Ok(bytes)
}
async fn fetch(urls: Vec<String>) -> io::Result<Vec<u8>> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(5);
    let permit = LIMIT.acquire().await.unwrap();
    tokio::task::spawn_blocking(move || {
        let _guard = permit;
        urls.iter()
            .find_map(|url| asset(url).ok())
            .ok_or_else(|| io::Error::other("TikTok media unavailable. Try the post again."))
    })
    .await?
}
fn ffmpeg(src: &Path) -> tokio::process::Command {
    let mut c = command("ffmpeg");
    c.args([
        "-v",
        "error",
        "-nostdin",
        "-protocol_whitelist",
        "file",
        "-i",
    ])
    .arg(src);
    c
}
pub async fn thumbnail(urls: Vec<String>) -> io::Result<Vec<u8>> {
    let data = fetch(urls).await?;
    let f = tempfile::NamedTempFile::new()?;
    std::fs::write(f.path(), data)?;
    let out = ffmpeg(f.path())
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=112:132:force_original_aspect_ratio=decrease,pad=112:132:(ow-iw)/2:(oh-ih)/2",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .output()
        .await?;
    if out.stdout.len() != SIZE[0] * SIZE[1] * 4 {
        return Err(unavailable());
    }
    Ok(out.stdout)
}
async fn encode(bytes: Vec<u8>, dst: &Path, audio: bool) -> io::Result<()> {
    let f = tempfile::NamedTempFile::new()?;
    std::fs::write(f.path(), bytes)?;
    let mut c = ffmpeg(f.path());
    if audio {
        c.args(["-vn", "-c:a", "libmp3lame", "-q:a", "2"]);
    } else {
        c.args(["-frames:v", "1", "-an", "-q:v", "2"]);
        if dst.extension().is_some_and(|s| s == "webp") {
            c.args(["-lossless", "1"]);
        }
    }
    if !c.arg(dst).output().await?.status.success() {
        return Err(io::Error::other(
            "FFmpeg could not convert the TikTok media.",
        ));
    }
    Ok(())
}
pub async fn download(
    input: String,
    sel: Selection,
    dir: &Path,
    report: impl Fn(f32, String),
) -> io::Result<PathBuf> {
    let g = inspect(input).await?.ok_or_else(unavailable)?;
    if g.id != sel.id
        || !FORMATS.contains(&sel.format.as_str())
        || sel.slides.is_empty()
        || sel.slides.len() > g.images.len()
    {
        return Err(unavailable());
    }
    let tmp = tempfile::tempdir_in(dir)?;
    let total = (sel.slides.len() + usize::from(sel.audio)) as f32;
    let mut first = None;
    for (i, &n) in sel.slides.iter().enumerate() {
        let urls = g.images.get(n).ok_or_else(unavailable)?;
        report(
            i as f32 / total,
            format!("Saving slide {} of {}", i + 1, sel.slides.len()),
        );
        let name = format!("Slide {:02}.{}", n + 1, sel.format);
        encode(fetch(urls.clone()).await?, &tmp.path().join(&name), false).await?;
        first.get_or_insert(name);
    }
    if sel.audio {
        report(sel.slides.len() as f32 / total, "Saving soundtrack".into());
        encode(
            fetch(vec![g.audio.ok_or_else(unavailable)?]).await?,
            &tmp.path().join("Soundtrack.mp3"),
            true,
        )
        .await?;
    }
    let mut folder = dir.join(format!("TikTok {}", g.id));
    let mut index = 2;
    while folder.try_exists()? {
        folder = dir.join(format!("TikTok {} ({index})", g.id));
        index += 1;
    }
    std::fs::rename(tmp.path(), &folder)?;
    Ok(folder.join(first.unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_and_parses() {
        let id = "7240568259186019630";
        assert!(candidate(&format!(
            "https://www.tiktok.com/@user/photo/{id}?x=1"
        )));
        assert!(candidate("https://vm.tiktok.com/abc/"));
        assert!(!candidate("https://vm.tiktok.com.fake.org/foo"));
        let html = r#"<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">{"__DEFAULT_SCOPE__":{"webapp.video-detail":{"itemInfo":{"itemStruct":{"id":"7240568259186019630","imagePost":{"images":[{"imageURL":{"urlList":["one"]}},{"imageURL":{"urlList":["two"]}}]}}}}}}</script>"#;
        let gallery = parse(html, id).unwrap().unwrap();
        assert_eq!(gallery.images[1][0], "two");
        assert!(gallery.audio.is_none());
        assert!(parse(html, "other").is_err());
    }
    #[tokio::test]
    #[ignore = "requires FFmpeg"]
    async fn converts_webp() {
        let dir = tempfile::tempdir().unwrap();
        let out = command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:size=64x48",
                "-frames:v",
                "1",
                "-f",
                "webp",
                "pipe:1",
            ])
            .output()
            .await
            .unwrap();
        for ext in FORMATS {
            let p = dir.path().join(format!("slide.{ext}"));
            encode(out.stdout.clone(), &p, false).await.unwrap();
            let file = std::fs::read(p).unwrap();
            assert!(match *ext {
                "jpg" => file.starts_with(&[255, 216]),
                "webp" => file.get(8..12) == Some(&b"WEBP"[..]),
                "png" => file.starts_with(b"\x89PNG"),
                _ => false,
            });
        }
    }
    #[tokio::test]
    #[ignore = "optional public post smoke test with RELAY_TEST_TIKTOK, FFmpeg and network"]
    async fn public_post() {
        let Ok(input) = std::env::var("RELAY_TEST_TIKTOK") else {
            return;
        };
        let g = inspect(input.clone()).await.unwrap().unwrap();
        println!("{} slides; audio {}", g.images.len(), g.audio.is_some());
        assert_eq!(
            thumbnail(g.images[0].clone()).await.unwrap().len(),
            SIZE[0] * SIZE[1] * 4
        );
        let dir = tempfile::tempdir().unwrap();
        let selection = Selection {
            id: g.id,
            slides: vec![1, 6],
            format: "jpg".into(),
            audio: true,
        };
        let result = download(input, selection, dir.path(), |_, s| println!("{s}"))
            .await
            .unwrap();
        assert!(result.ends_with("Slide 02.jpg"));
        assert!(result.with_file_name("Slide 07.jpg").is_file());
        assert!(result.with_file_name("Soundtrack.mp3").is_file());
        assert_eq!(result.parent().unwrap().read_dir().unwrap().count(), 3);
    }
}
