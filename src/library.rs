use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub input: String,
    pub name: String,
    pub convert: bool,
    pub settings: Settings,
    #[serde(default)]
    pub clip: Option<crate::downloader::Clip>,
    #[serde(default)]
    pub gallery: Option<crate::tiktok::Selection>,
    #[serde(default)]
    pub crop: Option<crate::crop::Area>,
}
impl Job {
    pub fn format(&self) -> &str {
        if let Some(g) = &self.gallery {
            &g.format
        } else if self.convert {
            &self.settings.target
        } else {
            &self.settings.format
        }
    }
}
#[derive(Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub cropped: bool,
    pub name: String,
    pub output: Option<PathBuf>,
    pub message: String,
    #[serde(default)]
    pub error: String,
    pub convert: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Library {
    pub queue: VecDeque<Job>,
    pub history: VecDeque<Record>,
    pub paused: bool,
}
impl Library {
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read(path) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    pub fn write(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(path)?;
        Ok(())
    }
    pub fn finish(&mut self, output: Option<PathBuf>, message: String) {
        if let Some(j) = self.queue.pop_front() {
            self.history.push_front(Record {
                name: j.name,
                output,
                message,
                error: String::new(),
                convert: j.convert,
                cropped: j.crop.is_some(),
            });
            self.history.truncate(200);
        }
    }
}
#[test]
fn restore_batch() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("jobs.json");
    let mut lib = Library::default();
    for name in ["first", "next"] {
        lib.queue.push_back(Job {
            input: name.into(),
            name: name.into(),
            convert: true,
            clip: None,
            gallery: None,
            crop: None,
            settings: Settings::default(),
        });
    }
    lib.paused = true;
    lib.write(&path).unwrap();
    let mut loaded: Library = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(loaded.paused);
    loaded.finish(Some("first.mp3".into()), "Saved".into());
    loaded.write(&path).unwrap();
    let restored: Library = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(restored.queue[0].name, "next");
    assert_eq!(restored.history[0].name, "first");
}
