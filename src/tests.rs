use crate::{runner, settings::Settings};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
};
#[test]
fn preferences() {
    let s = Settings {
        compact: true,
        ..Settings::default()
    };
    let back: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    assert!(s == back);
}

#[tokio::test]
#[ignore = "requires ffmpeg, ffprobe and yt-dlp on PATH"]
async fn media() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let src = dir.join("test clip.mkv");
    assert!(
        runner::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=128x96:rate=12",
                "-f",
                "lavfi",
                "-i",
                "sine",
                "-t",
                "3",
                "-c:v",
                "libx264",
                "-c:a",
                "aac"
            ])
            .arg(&src)
            .status()
            .await
            .unwrap()
            .success()
    );
    use crate::{crop, downloader::Clip, library::Job};
    let media = crop::inspect(&src).await.unwrap();
    assert_eq!(media.size, [128, 96]);
    let strip = crop::frames(&src, 0, crop::THUMB, 32).await.unwrap();
    assert_eq!(strip.len(), 3 * 96 * 60 * 4);
    let later = crop::frames(&src, 1, media.preview, 1).await.unwrap();
    assert_ne!(
        later,
        crop::frames(&src, 0, media.preview, 1).await.unwrap()
    );
    let mut s = Settings {
        download: dir.display().to_string(),
        ..Settings::default()
    };
    let input = src.display().to_string();
    for target in crate::converter::TARGETS {
        s.target = target.to_string();
        let progress = AtomicBool::new(false);
        runner::run(s.clone(), input.clone(), true, |p, _| {
            if p > 0. {
                progress.store(true, Ordering::Relaxed)
            }
        })
        .await
        .unwrap_or_else(|e| panic!("{target} {e}"));
        assert!(
            dir.join(format!("test clip-converted.{target}"))
                .metadata()
                .unwrap()
                .len()
                > 0
        );
        if *target == "mp4" {
            assert!(progress.load(Ordering::Relaxed));
        }
    }
    assert_eq!(
        runner::run(s.clone(), input, true, |_, _| {})
            .await
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AlreadyExists
    );
    let bad = dir.join("bad.mp4");
    fs::write(&bad, b"invalid").unwrap();
    assert!(
        runner::run(s.clone(), bad.display().to_string(), true, |_, _| {})
            .await
            .unwrap_err()
            .to_string()
            .contains("Invalid data")
    );
    let bytes = fs::read(dir.join("test clip-converted.mp4")).unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sample.mp4", server.local_addr().unwrap());
    let page = url.replace("sample.mp4", "page.html");
    let html = format!(
        r#"<html><head><title>Preview test</title></head><body><video controls poster="{}"><source src="{url}" type="video/mp4"></video></body></html>"#,
        url.replace("sample.mp4", "poster.jpg")
    );
    for (source, target) in [(&src, "mp4"), (&dir.join("test clip-converted.jpg"), "png")] {
        let original = crop::inspect(source).await.unwrap();
        assert_eq!(original.seconds == 0, target == "png");
        let mut settings = s.clone();
        settings.same = true;
        settings.target = target.into();
        let cropped = runner::execute(
            Job {
                input: source.display().to_string(),
                name: String::new(),
                convert: true,
                settings,
                clip: None,
                gallery: None,
                crop: Some(crop::Area {
                    x: 12,
                    y: 6,
                    w: 64,
                    h: 42,
                }),
            },
            |_, _| {},
        )
        .await
        .unwrap();
        assert_eq!(crop::inspect(&cropped).await.unwrap().size, [64, 42]);
    }
    let poster = fs::read(dir.join("test clip-converted.jpg")).unwrap();
    std::thread::spawn(move || {
        for mut conn in server.incoming().flatten() {
            let mut buf = [0; 4096];
            let _ = conn.read(&mut buf);
            let (content, bytes) = if buf.starts_with(b"GET /page.html") {
                ("text/html", html.as_bytes())
            } else if buf.starts_with(b"GET /empty.html") {
                ("text/html", b"<html>Nothing here</html>".as_slice())
            } else if buf.starts_with(b"GET /poster.jpg") {
                ("image/jpeg", poster.as_slice())
            } else {
                ("video/mp4", bytes.as_slice())
            };
            let _ = write!(
                conn,
                "HTTP/1.1 200 OK\r\nContent-Type: {content}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            let _ = conn.write_all(bytes);
        }
    });
    assert!(
        matches!(crate::preview::fetch(&page.replace("page.html","empty.html")).await,Err(e) if e.kind()==std::io::ErrorKind::Unsupported)
    );
    let preview = crate::preview::fetch(&page).await.unwrap();
    assert!(preview.rgba.is_some(), "thumbnail missing");
    let meta = crate::preview::fetch(&url).await.unwrap();
    assert!(meta.title.contains("sample"));
    let seen = AtomicBool::new(false);
    let saved = runner::run(s.clone(), url.clone(), false, |p, m| {
        println!("{p} {m}");
        if p > 0. {
            seen.store(true, Ordering::Relaxed)
        }
    })
    .await
    .unwrap();
    assert!(seen.load(Ordering::Relaxed));
    assert_eq!(saved, dir.join("sample [sample].mp4"));
    assert!(saved.exists());

    let clipped = runner::execute(
        Job {
            input: url.clone(),
            name: String::new(),
            convert: false,
            settings: s.clone(),
            clip: Clip::parse("0:01", "0:02"),
            gallery: None,
            crop: None,
        },
        |_, _| {},
    )
    .await
    .unwrap();
    assert!((crate::converter::duration(&clipped).await.unwrap() - 1.).abs() < 0.25);
    // Exercise yt-dlp's nested FFmpeg invocation without reusing the video output.
    s.format = "mp3".into();
    s.download = dir.join("audio").display().to_string();
    let audio = runner::run(s, url, false, |_, _| {}).await.unwrap();
    assert_eq!(audio.extension().unwrap(), "mp3");
    assert!(audio.metadata().unwrap().len() > 0);
}

#[tokio::test]
#[ignore = "requires yt-dlp on PATH"]
async fn cancel_download() {
    let dir = tempfile::tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/slow.mp4", server.local_addr().unwrap());
    let (tx, rx) = tokio::sync::oneshot::channel();
    let connection = std::thread::spawn(move || {
        let (mut conn, _) = server.accept().unwrap();
        conn.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut buf = [0; 4096];
        assert!(conn.read(&mut buf).unwrap() > 0);
        tx.send(()).unwrap();
        loop {
            match conn.read(&mut buf) {
                Ok(0) => break,
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(e) => panic!("{e}"),
                _ => {}
            }
        }
    });
    let s = Settings {
        download: dir.path().display().to_string(),
        ..Settings::default()
    };
    tokio::select! {
    _=rx=>{},
    res=runner::run(s,url,false,|_,_|{})=>panic!("{res:?}"),
    _=tokio::time::sleep(std::time::Duration::from_secs(15))=>panic!("No connection"),
    }
    connection.join().unwrap();
}

#[tokio::test]
#[ignore = "requires FFmpeg"]
async fn size_cap() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("source.mkv");
    assert!(
        runner::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=640x360:rate=24",
                "-f",
                "lavfi",
                "-i",
                "sine",
                "-t",
                "6",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac"
            ])
            .arg(&src)
            .status()
            .await
            .unwrap()
            .success()
    );
    let s = Settings {
        target: "mp4".into(),
        limit: true,
        mb: 1,
        preset: "Fast".into(),
        ..Default::default()
    };
    let dst = runner::run(s, src.display().to_string(), true, |_, _| {})
        .await
        .unwrap();
    assert!(dst.metadata().unwrap().len() <= 1_000_000);
    assert!(crate::converter::duration(&dst).await.unwrap() > 5.9);
}
