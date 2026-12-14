use serde::{Deserialize, Serialize};
use std::{io, path::PathBuf};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub notify: bool,
    pub motion: bool,
    pub limit: bool,
    pub mb: u32,
    pub compact: bool,
    pub tray: bool,
    pub startup: bool,
    pub auto_update: bool,
    pub update_relay: bool,
    pub reveal: bool,
    pub download: String,
    pub convert: String,
    pub same: bool,
    pub format: String,
    pub target: String,
    pub quality: String,
    pub rate: String,
    pub preset: String,
}
impl Default for Settings {
    fn default() -> Self {
        let path = if cfg!(windows) {
            r"C:\Downloads".into()
        } else {
            dirs::download_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .display()
                .to_string()
        };
        Self {
            theme: "Ember".into(),
            notify: false,
            motion: true,
            limit: false,
            mb: 25,
            compact: false,
            tray: false,
            startup: false,
            auto_update: false,
            update_relay: true,
            reveal: false,
            download: path.clone(),
            convert: path,
            same: true,
            format: "mp4".into(),
            target: "mp3".into(),
            quality: "Best".into(),
            rate: "192".into(),
            preset: "High".into(),
        }
    }
}
pub fn path() -> io::Result<PathBuf> {
    Ok(dirs::config_dir()
        .ok_or_else(|| io::Error::other("No configuration directory"))?
        .join("RelayMedia/settings.json"))
}
impl Settings {
    pub fn load() -> io::Result<Self> {
        match std::fs::read(path()?) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self) -> io::Result<()> {
        let path = path()?;
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, self)?;
        tmp.persist(path)?;
        Ok(())
    }
}
