use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

const API: &str = "https://api.github.com/repos/helloimsean/relay-media/releases/latest";
const ASSET: &str = "Relay-Media-Update-x64.exe";
const LIMIT: u64 = 32 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn candidate(release: Release, current: &str) -> io::Result<Option<(Version, Asset)>> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version =
        Version::parse(release.tag_name.trim_start_matches('v')).map_err(io::Error::other)?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version <= Version::parse(current).map_err(io::Error::other)?
    {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == ASSET)
        .ok_or_else(|| io::Error::other("No Windows update asset in the latest release"))?;
    if !(1..=LIMIT).contains(&asset.size) || asset.digest.is_none() {
        return Err(io::Error::other("Invalid update size or missing checksum"));
    }
    Ok(Some((version, asset)))
}

fn verified_bytes(reader: impl Read, asset: &Asset) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(asset.size.min(LIMIT) + 1)
        .read_to_end(&mut bytes)?;
    let checksum = format!("sha256:{:x}", Sha256::digest(&bytes));
    if bytes.len() as u64 != asset.size
        || asset.digest.as_ref() != Some(&checksum)
        || !bytes.starts_with(b"MZ")
    {
        return Err(io::Error::other("Update verification failed"));
    }
    Ok(bytes)
}

pub struct Ready {
    pub version: Version,
    file: tempfile::TempPath,
}

pub fn check() -> io::Result<Option<Ready>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(concat!("Relay-Media/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .max_redirects(4)
        .timeout_global(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut response = agent
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(io::Error::other)?;
    let release = serde_json::from_reader(response.body_mut().as_reader().take(1024 * 1024))?;
    let Some((version, asset)) = candidate(release, env!("CARGO_PKG_VERSION"))? else {
        return Ok(None);
    };
    // Only download the fixed asset from this repository, never a URL supplied in the release body.
    let url =
        format!("https://github.com/helloimsean/relay-media/releases/download/v{version}/{ASSET}");
    let mut download = agent.get(&url).call().map_err(io::Error::other)?;
    let bytes = verified_bytes(download.body_mut().as_reader(), &asset)?;
    let exe = std::env::current_exe()?;
    let mut staged = tempfile::Builder::new()
        .prefix(".relay-update-")
        .tempfile_in(exe.parent().unwrap())?;
    staged.write_all(&bytes)?;
    staged.as_file().sync_all()?;
    Ok(Some(Ready {
        version,
        file: staged.into_temp_path(),
    }))
}

impl Ready {
    pub fn install(self) -> io::Result<()> {
        let exe = std::env::current_exe()?;
        swap(&exe, self.file)
    }
}

// Windows allows renaming a running executable. Keep its previous copy until
// the next successful upgrade, and restore it on a failed second rename.
fn swap(exe: &Path, staged: tempfile::TempPath) -> io::Result<()> {
    let old = exe.with_extension("exe.relay-backup");
    fs::rename(exe, &old)?;
    if let Err(e) = staged.persist_noclobber(exe) {
        if let Err(rollback) = fs::rename(&old, exe) {
            return Err(io::Error::other(format!(
                "Could not restore Relay ({rollback}). Backup: {}",
                old.display()
            )));
        }
        return Err(e.error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: ASSET.into(),
                size: 4,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"MZok"))),
            }],
        }
    }
    #[test]
    fn stable_upgrades_only() {
        for tag in ["v0.2.0", "v0.2.1", "v0.3.0-beta.1"] {
            assert!(candidate(release(tag), "0.2.1").unwrap().is_none());
        }
        let mut next = release("v0.2.10");
        next.prerelease = true;
        assert!(candidate(next, "0.2.1").unwrap().is_none());
        let (_, asset) = candidate(release("v0.2.10"), "0.2.1").unwrap().unwrap();
        assert!(verified_bytes(&b"MZok"[..], &asset).is_ok());
        for bytes in [b"MZno".as_slice(), b"MZ", b"MZok!"] {
            assert!(verified_bytes(bytes, &asset).is_err())
        }
        let mut bad = release("v1.0.0");
        bad.assets[0].digest = None;
        assert!(candidate(bad, "0.2.1").is_err());
    }
    #[test]
    fn restore_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        fs::write(&exe, "old").unwrap();
        let staged = tempfile::NamedTempFile::new_in(dir.path())
            .unwrap()
            .into_temp_path();
        fs::remove_file(&staged).unwrap();
        assert!(swap(&exe, staged).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        let mut staged = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
        staged.write_all(b"new").unwrap();
        swap(&exe, staged.into_temp_path()).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            fs::read(exe.with_extension("exe.relay-backup")).unwrap(),
            b"old"
        );
    }
    #[test]
    fn replace_running_copy() {
        // Run this test again from an isolated copy. Only that copy may swap itself.
        let me = std::env::current_exe().unwrap();
        if me.file_name().unwrap() == "relay-swap-fixture.exe" {
            let mut replacement = tempfile::NamedTempFile::new_in(me.parent().unwrap()).unwrap();
            replacement.write_all(b"test replacement").unwrap();
            swap(&me, replacement.into_temp_path()).unwrap();
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("relay-swap-fixture.exe");
        fs::copy(&me, &copy).unwrap();
        let status = std::process::Command::new(&copy)
            .args(["--exact", "update::tests::replace_running_copy"])
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(fs::read(copy).unwrap(), b"test replacement");
    }
    #[test]
    #[ignore = "contacts GitHub"]
    fn live_release() {
        check().unwrap();
    }
}
