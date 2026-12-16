use crate::{converter, downloader};
use std::{io, path::PathBuf, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    process::Command,
};
pub fn adjacent_tool(name: &str) -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .filter(|p| p.is_file())
}
pub fn command(name: &str) -> Command {
    let executable = adjacent_tool(name).unwrap_or_else(|| name.into());
    let mut c = Command::new(executable);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    #[cfg(unix)]
    c.process_group(0);
    c.stdin(Stdio::null()).kill_on_drop(true);
    c
}
async fn capture(name: &str, arg: &str) -> String {
    let limit = if arg == "-U" { 120 } else { 20 };
    match tokio::time::timeout(
        std::time::Duration::from_secs(limit),
        command(name).arg(arg).output(),
    )
    .await
    {
        Ok(Ok(out)) => format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
        .trim()
        .to_owned(),
        Ok(Err(e)) => format!("{name}: {e}"),
        Err(_) => format!("{name} {arg} timed out"),
    }
}
pub async fn versions(update: bool) -> [String; 3] {
    let msg = if update {
        capture("yt-dlp", "-U").await
    } else {
        String::new()
    };
    let (yt, ff) = tokio::join!(
        capture("yt-dlp", "--version"),
        capture("ffmpeg", "-version")
    );
    [yt, ff.lines().next().unwrap_or("Unknown").into(), msg]
}

#[cfg(windows)]
mod tree {
    use windows_sys::Win32::{Foundation::CloseHandle, System::JobObjects::*};
    pub struct Tree(isize);
    impl Tree {
        pub fn attach(child: &tokio::process::Child) -> std::io::Result<Self> {
            // The job handle stays owned by Tree until completion or future cancellation.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let guard = Self(job as isize);
                if AssignProcessToJobObject(job, child.raw_handle().unwrap()) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(guard)
            }
        }
    }
    impl Drop for Tree {
        fn drop(&mut self) {
            unsafe {
                TerminateJobObject(self.0 as _, 1);
                CloseHandle(self.0 as _);
            }
        }
    }
}
#[cfg(unix)]
mod tree {
    pub struct Tree(i32);
    impl Tree {
        pub fn attach(child: &tokio::process::Child) -> std::io::Result<Self> {
            Ok(Self(child.id().unwrap() as i32))
        }
    }
    impl Drop for Tree {
        fn drop(&mut self) {
            unsafe {
                libc::kill(-self.0, libc::SIGKILL);
            }
        }
    }
}
#[cfg(test)]
pub async fn run(
    s: crate::settings::Settings,
    input: String,
    convert: bool,
    report: impl Fn(f32, String),
) -> io::Result<PathBuf> {
    execute(
        crate::library::Job {
            settings: s,
            input,
            convert,
            name: String::new(),
            clip: None,
            gallery: None,
            crop: None,
        },
        report,
    )
    .await
}
pub async fn execute(
    job: crate::library::Job,
    report: impl Fn(f32, String),
) -> io::Result<PathBuf> {
    let crate::library::Job {
        settings: s,
        input,
        convert,
        clip,
        crop,
        gallery,
        ..
    } = job;
    let src = if convert {
        std::fs::canonicalize(&input)?
    } else {
        PathBuf::new()
    };
    let dir = if convert && s.same {
        src.parent()
            .ok_or_else(|| io::Error::other("Select a file"))?
            .to_owned()
    } else if convert {
        s.convert.clone().into()
    } else {
        s.download.clone().into()
    };
    if dir.as_os_str().is_empty() {
        return Err(io::Error::other("Choose an output directory"));
    }
    std::fs::create_dir_all(&dir)?;
    let dir = std::path::absolute(dir)?;
    let mut pending = None;
    let mut passes = None;
    let (mut cmd, duration) = if convert {
        if !src.is_file() || !converter::TARGETS.contains(&s.target.as_str()) {
            return Err(io::Error::other("Invalid source or target"));
        }
        let stem = src.file_stem().unwrap();
        let output = |suffix: &str| {
            let mut file = stem.to_owned();
            file.push(format!("-{suffix}.{}", s.target));
            dir.join(file)
        };
        let dst = if crop.is_some() {
            let mut dst = output("cropped");
            let mut n = 2;
            while dst.try_exists()? {
                dst = output(&format!("cropped-{n}"));
                n += 1;
            }
            dst
        } else {
            output("converted")
        };
        if dst.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Already exists: {}", dst.display()),
            ));
        }
        let tmp = tempfile::Builder::new()
            .suffix(&format!(".{}", s.target))
            .tempfile_in(&dir)?
            .into_temp_path();
        let length = converter::duration(&src).await;
        let cmd = if let Some(area) = crop {
            crate::crop::encode(&src, &tmp, area, &s.target)?
        } else if s.limit && converter::supports_size(&s.target) {
            report(0., "Analyzing video for size limit…".into());
            let logs = passes.insert(tempfile::tempdir()?);
            converter::compress(&s, &src, &tmp, length, logs.path()).await?
        } else {
            converter::build(&s, &src, &tmp)
        };
        pending = Some((tmp, dst));
        (cmd, length)
    } else {
        let input =
            downloader::normalize(&input).ok_or_else(|| io::Error::other("Unsupported link"))?;
        if let Some(sel) = gallery {
            let file = crate::tiktok::download(input, sel, &dir, report).await?;
            if s.reveal
                && let Some(folder) = file.parent()
            {
                let _ = open::that_detached(folder);
            }
            return Ok(file);
        }
        if !downloader::FORMATS.contains(&s.format.as_str()) {
            return Err(io::Error::other("Invalid URL or format"));
        }
        (downloader::build(&s, &input, &dir, clip), None)
    };
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            io::Error::other(format!(
                "Cannot start {}: {e}",
                if convert { "ffmpeg" } else { "yt-dlp" }
            ))
        })?;
    let _tree = tree::Tree::attach(&child)?;
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut stderr = child.stderr.take().unwrap();
    let mut downloaded = None;
    let progress = async {
        while let Some(line) = stdout.next_line().await? {
            if convert {
                if let Some(t) = line
                    .strip_prefix("out_time_us=")
                    .and_then(|v| v.parse::<f32>().ok())
                {
                    let secs = t / 1e6;
                    report(
                        duration.map_or(0., |d| secs / d),
                        format!("Encoding   ·   {secs:.1} s"),
                    );
                }
            } else if let Some(path) = line.strip_prefix("relay-path|") {
                downloaded = Some(PathBuf::from(path));
            } else if let Some((p, msg)) = downloader::progress(&line) {
                report(p, msg)
            } else if line.starts_with('[') {
                report(0., line)
            }
        }
        Ok::<_, io::Error>(())
    };
    let errors = async {
        let mut buf = [0u8; 4096];
        let mut log = Vec::new();
        loop {
            let n = stderr.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            log.extend_from_slice(&buf[..n]);
            if log.len() > 32768 {
                log.drain(..log.len() - 32768);
            }
        }
        Ok::<_, io::Error>(log)
    };
    let (status, (), log) = tokio::try_join!(child.wait(), progress, errors)?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "{status}\n{}",
            String::from_utf8_lossy(&log)
        )));
    }
    let output = if let Some((tmp, dst)) = pending {
        if crop.is_none()
            && s.limit
            && converter::supports_size(&s.target)
            && tmp.metadata()?.len() > u64::from(s.mb) * 1_000_000
        {
            return Err(io::Error::other(
                "Output exceeded the size limit. Try a larger target.",
            ));
        }
        tmp.persist_noclobber(&dst).map_err(|e| e.error)?;
        dst
    } else {
        let file =
            downloaded.ok_or_else(|| io::Error::other("yt-dlp did not report a saved file"))?;
        verify_output(&dir, &file, &s.format)?;
        file
    };
    if s.reveal {
        let _ = open::that_detached(&dir);
    }
    Ok(output)
}

fn verify_output(dir: &std::path::Path, path: &std::path::Path, format: &str) -> io::Result<()> {
    let resolved = path.canonicalize()?;
    if !resolved.is_file()
        || resolved.parent() != Some(dir.canonicalize()?.as_path())
        || resolved.extension().and_then(|v| v.to_str()) != Some(format)
        || path.extension() != resolved.extension()
    {
        return Err(io::Error::other("Unexpected download location or format"));
    }
    Ok(())
}

pub fn history_target(path: &std::path::Path, folder: bool) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    if folder {
        return path
            .parent()
            .map(std::path::Path::to_owned)
            .ok_or_else(|| io::Error::other("Missing output folder"));
    }
    if !path.is_file()
        || !path
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|ext| converter::TARGETS.contains(&ext))
    {
        return Err(io::Error::other("Only supported media files can be opened"));
    }
    Ok(path)
}

#[test]
fn validates_media_paths() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("media");
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("demo.mp4");
    let other = root.path().join("outside.mp4");
    let unsupported = folder.join("note.txt");
    for p in [&file, &other, &unsupported] {
        std::fs::write(p, b"").unwrap();
    }
    assert!(verify_output(&folder, &file, "mp4").is_ok());
    assert!(verify_output(&folder, &other, "mp4").is_err());
    assert!(verify_output(&folder, &file, "mkv").is_err());
    assert!(history_target(&unsupported, false).is_err());
    assert!(history_target(&file, false).is_ok());
}
