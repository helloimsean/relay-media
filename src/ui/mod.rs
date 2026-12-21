mod cropper;
mod slides;
mod style;
use crate::{converter, downloader, runner, settings::Settings};
use eframe::egui::*;
use std::sync::mpsc::{self, Receiver, Sender};
mod jobs;
#[cfg(windows)]
mod updates;
mod views;
use crate::{
    library::{Job, Library},
    preview::Preview,
};
use std::path::PathBuf;
use tokio::sync::watch;
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Download,
    Convert,
    Cropper,
    Queue,
    History,
    Settings,
}
#[derive(Clone, Copy, PartialEq)]
enum Picker {
    Source,
    Crop,
    Download,
    Convert,
}
enum Event {
    #[cfg(windows)]
    Release(std::io::Result<Option<crate::update::Ready>>),
    Progress(f32, String),
    Finished(Result<Option<PathBuf>, String>),
    Files(Vec<String>),
    Video(u64),
    Gallery(u64, String, usize, bool),
    Thumb(u64, usize, Vec<u8>),
    GalleryError(u64),
    Preview(u64, Option<Preview>, bool),
    Error(String),
    Versions([String; 3]),
    Picked(Picker, String),
}
#[derive(Clone)]
struct Bus(Sender<Event>, Context);
impl Bus {
    fn send(&self, event: Event) {
        let _ = self.0.send(event);
        self.1.request_repaint();
    }
}
pub struct App {
    s: Settings,
    page: Page,
    url: String,
    rejected: Option<f64>,
    timestamp: bool,
    start_at: String,
    end_at: String,
    cropper: cropper::Editor,
    files: Vec<String>,
    lib: Library,
    jobs_path: Option<PathBuf>,
    gallery: Option<slides::Picker>,
    detecting: bool,
    gallery_error: bool,
    normalized: Option<String>,
    unsupported: bool,
    show_sites: bool,
    validate_at: Option<f64>,
    probe_url: String,
    probe_id: u64,
    probe: Option<tokio::task::JoinHandle<()>>,
    preview: Option<(Preview, Option<TextureHandle>)>,
    rx: Receiver<Event>,
    bus: Bus,
    cancel: Option<watch::Sender<()>>,
    job: Page,
    progress: f32,
    status: String,
    failed: bool,
    versions: [String; 3],
    checking: bool,
    error: String,
    dirty: Option<std::time::Instant>,
    previous: Settings,
    #[cfg(windows)]
    updater: updates::Updater,
    #[cfg(windows)]
    tray: Option<tray_icon::TrayIcon>,
    #[cfg(windows)]
    quit: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl App {
    pub fn new(ctx: Context) -> Self {
        style::fonts(&ctx);
        let (tx, rx) = mpsc::channel();
        let mut error = String::new();
        let s = Settings::load().unwrap_or_else(|e| {
            error = e.to_string();
            Settings::default()
        });
        let jobs_path = crate::settings::path()
            .ok()
            .map(|p| p.with_file_name("jobs.json"));
        let lib = jobs_path
            .as_deref()
            .and_then(|p| Library::load(p).map_err(|e| error = e.to_string()).ok())
            .unwrap_or_default();
        let mut app = Self::from_state(s, lib, jobs_path, Bus(tx, ctx), rx);
        app.apply_style(&app.bus.1);
        app.error = error;
        app.check(app.s.auto_update);
        #[cfg(windows)]
        if !cfg!(debug_assertions) {
            app.setup_windows();
        }
        app
    }
    fn from_state(
        s: Settings,
        lib: Library,
        jobs_path: Option<PathBuf>,
        bus: Bus,
        rx: Receiver<Event>,
    ) -> Self {
        Self {
            previous: s.clone(),
            #[cfg(windows)]
            updater: Default::default(),
            s,
            page: Page::Download,
            url: String::new(),
            rejected: None,
            timestamp: false,
            start_at: String::new(),
            end_at: String::new(),
            cropper: Default::default(),
            files: vec![],
            lib,
            jobs_path,
            gallery: None,
            detecting: false,
            gallery_error: false,
            normalized: None,
            unsupported: false,
            show_sites: false,
            validate_at: None,
            probe_url: String::new(),
            probe_id: 0,
            probe: None,
            preview: None,
            rx,
            bus,
            cancel: None,
            job: Page::Download,
            progress: 0.,
            status: String::new(),
            failed: false,
            versions: Default::default(),
            checking: false,
            error: String::new(),
            dirty: None,
            #[cfg(windows)]
            tray: None,
            #[cfg(windows)]
            quit: Default::default(),
        }
    }
    fn apply_style(&self, ctx: &Context) {
        style::apply(ctx, &self.s.theme, self.s.compact);
        ctx.style_mut(|s| s.animation_time = if self.s.motion { 0.15 } else { 0. });
    }
    fn check(&mut self, update: bool) {
        self.checking = true;
        let bus = self.bus.clone();
        tokio::spawn(async move {
            bus.send(Event::Versions(runner::versions(update).await));
        });
    }
    fn save_jobs(&mut self) {
        let Some(path) = self.jobs_path.as_deref() else {
            self.error = "No storage directory for queue".into();
            self.lib.paused = true;
            return;
        };
        if let Err(e) = self.lib.write(path) {
            self.error = format!("Cannot save queue: {e}");
            self.lib.paused = true;
        }
    }
    fn start(&mut self) {
        let convert = self.page == Page::Convert;
        if !convert
            && (self.unsupported
                || self.normalized.is_none()
                || self.waiting_gallery()
                || self.gallery.as_ref().is_some_and(|g| g.count() == 0))
        {
            return;
        }
        let inputs = if convert {
            std::mem::take(&mut self.files)
        } else {
            vec![self.normalized.clone().unwrap()]
        };
        for input in inputs {
            let name = if convert {
                std::path::Path::new(&input)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                self.gallery
                    .as_ref()
                    .map(|g| format!("TikTok {} · {} slides", g.id, g.count()))
                    .or_else(|| self.preview.as_ref().map(|x| x.0.title.clone()))
                    .unwrap_or_else(|| {
                        url::Url::parse(&input)
                            .ok()
                            .and_then(|u| u.host_str().map(str::to_owned))
                            .unwrap_or_else(|| "Download".into())
                    })
            };
            self.lib.queue.push_back(Job {
                input,
                gallery: if convert {
                    None
                } else {
                    self.gallery.as_ref().map(|g| g.selection())
                },
                clip: if !convert && self.gallery.is_none() && self.timestamp {
                    downloader::Clip::parse(&self.start_at, &self.end_at)
                } else {
                    None
                },
                crop: None,
                name,
                convert,
                settings: self.s.clone(),
            });
        }
        if !convert {
            self.url.clear();
            self.timestamp = false;
            self.start_at.clear();
            self.end_at.clear();
            self.reset_probe();
        }
        self.save_jobs();
        self.bus.1.request_repaint();
    }
    fn advance(&mut self) {
        if self.checking || self.cancel.is_some() || self.lib.paused {
            return;
        }
        let Some(job) = self.lib.queue.front().cloned() else {
            return;
        };
        let (tx, mut rx) = watch::channel(());
        self.cancel = Some(tx);
        self.job = if job.crop.is_some() {
            Page::Cropper
        } else if job.convert {
            Page::Convert
        } else {
            Page::Download
        };
        self.progress = 0.;
        self.status = format!("Starting {}", job.name);
        self.failed = false;
        let bus = self.bus.clone();
        tokio::spawn(async move {
            let result = tokio::select! {
            _=rx.changed()=>Ok(None),
            result=runner::execute(job,|p,msg|bus.send(Event::Progress(p,msg)))=>result.map(Some).map_err(|e|e.to_string())
            };
            bus.send(Event::Finished(result));
        });
    }
    fn events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                #[cfg(windows)]
                Event::Release(result) => self.updater.receive(result, self.s.update_relay),
                Event::Progress(p, msg) => {
                    self.progress = p.clamp(0., 0.999);
                    self.status = msg
                }
                Event::Finished(result) => {
                    self.cancel = None;
                    self.failed = result.is_err();
                    let (output, label) = match result {
                        Ok(Some(path)) => {
                            self.progress = 1.;
                            self.status = format!("Saved to {}", path.display());
                            (Some(path), "Saved")
                        }
                        Ok(None) => {
                            self.status = "Cancelled".into();
                            (None, "Cancelled")
                        }
                        Err(e) => {
                            self.status = e;
                            (None, "Failed")
                        }
                    };
                    self.lib.finish(output, label.to_owned());
                    if self.failed
                        && let Some(item) = self.lib.history.front_mut()
                    {
                        item.error = self
                            .status
                            .lines()
                            .filter(|l| !l.contains("://"))
                            .collect::<Vec<_>>()
                            .join("\n")
                            .chars()
                            .take(1500)
                            .collect();
                    }
                    self.save_jobs();
                    #[cfg(windows)]
                    if self.s.notify
                        && (self.lib.queue.is_empty() || self.failed || self.lib.paused)
                        && label != "Cancelled"
                    {
                        let bus = self.bus.clone();
                        let msg = if self.failed {
                            "A job failed. Check History for details."
                        } else if self.lib.queue.is_empty() {
                            "Queue finished. Open History to see your files."
                        } else {
                            "Job completed. Queue paused."
                        };
                        tokio::task::spawn_blocking(move || {
                            if let Err(e) = crate::windows::notify(msg) {
                                bus.send(Event::Error(e))
                            }
                        });
                    }
                }
                Event::Files(files) => self.files = files,
                Event::Error(e) => self.error = e,
                Event::Video(id) => {
                    if id == self.probe_id {
                        self.detecting = false;
                    }
                }
                Event::Gallery(id, post, count, audio) => {
                    if id == self.probe_id {
                        self.detecting = false;
                        self.gallery = Some(slides::Picker::new(post, count, audio))
                    }
                }
                Event::Thumb(id, n, data) => {
                    if id == self.probe_id
                        && let Some(g) = &mut self.gallery
                    {
                        g.thumbnail(&self.bus.1, n, &data);
                    }
                }
                Event::GalleryError(id) => {
                    if id == self.probe_id {
                        self.detecting = false;
                        self.gallery_error = true;
                    }
                }
                Event::Preview(id, preview, rejected) => {
                    if self.probe_id == id {
                        self.unsupported = rejected;
                        if rejected {
                            self.validate_at.get_or_insert(0.);
                        }
                        self.preview = preview.map(|mut p| {
                            let tex = p.rgba.take().map(|data| {
                                self.bus.1.load_texture(
                                    "thumbnail",
                                    ColorImage::from_rgba_unmultiplied([240, 136], &data),
                                    TextureOptions::LINEAR,
                                )
                            });
                            (p, tex)
                        });
                    }
                }
                Event::Versions(v) => {
                    self.versions = v;
                    self.checking = false
                }
                Event::Picked(Picker::Convert, p) => self.s.convert = p,
                Event::Picked(Picker::Download, p) => self.s.download = p,
                Event::Picked(Picker::Crop, p) => self.cropper.load(p, &self.bus.1),
                Event::Picked(Picker::Source, _) => unreachable!(),
            }
        }
    }
}
impl Bus {
    fn pick(&self, page: Picker) {
        let bus = self.clone();
        tokio::task::spawn_blocking(move || {
            let dialog = rfd::FileDialog::new();
            let path = if page == Picker::Crop {
                dialog.pick_file()
            } else if page == Picker::Source {
                if let Some(paths) = dialog.pick_files() {
                    bus.send(Event::Files(
                        paths.into_iter().map(|p| p.display().to_string()).collect(),
                    ));
                }
                return;
            } else {
                dialog.pick_folder()
            };
            if let Some(p) = path {
                bus.send(Event::Picked(page, p.display().to_string()));
            }
        });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        #[cfg(windows)]
        if self.updater.closing {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        self.events();
        self.advance();
        let files = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.as_ref().map(|p| p.display().to_string()))
                .collect::<Vec<_>>()
        });
        if !files.is_empty() && self.page == Page::Cropper {
            self.cropper.load(files[0].clone(), ctx);
        } else if !files.is_empty() {
            self.files = files;
            self.page = Page::Convert;
        }
        #[cfg(windows)]
        {
            if self.s.tray && self.tray.is_none() {
                match crate::windows::tray(ctx.clone(), self.quit.clone()) {
                    Ok(t) => self.tray = Some(t),
                    Err(e) => {
                        self.error = e.to_string();
                        self.s.tray = false;
                    }
                }
            } else if !self.s.tray {
                self.tray = None;
            }
            if self.tray.is_some()
                && ctx.input(|i| i.viewport().close_requested())
                && !self.quit.load(std::sync::atomic::Ordering::Acquire)
            {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.cropper.pause();
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
        }
        let small = ctx.screen_rect().width() < 830.;
        self.sidebar(ctx, small);
        if self.page != Page::Cropper {
            self.cropper.pause();
        }

        #[cfg(windows)]
        self.update_banner(ctx);
        if !self.status.is_empty() {
            TopBottomPanel::bottom("transfer")
                .resizable(false)
                .frame(
                    Frame::new()
                        .fill(ctx.style().visuals.window_fill)
                        .inner_margin(Margin::symmetric(if small { 22 } else { 36 }, 12)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let task = if self.job == Page::Cropper {
                            "Crop"
                        } else if self.job == Page::Convert {
                            "Conversion"
                        } else {
                            "Download"
                        };
                        let state = if self.cancel.is_some() {
                            format!("{task}   {:.0}%", self.progress * 100.)
                        } else if self.failed {
                            format!("{task} failed")
                        } else if self.status == "Cancelled" {
                            format!("{task} cancelled")
                        } else {
                            format!("{task} complete")
                        };
                        if self.cancel.is_some() {
                            self.activity(ui);
                        }
                        ui.label(style::title(&state, 16.));
                        if self.cancel.is_some()
                            && let Some(job) = self.lib.queue.front()
                        {
                            ui.add_sized(
                                [ui.available_width() - 105., 24.],
                                Label::new(&job.name).truncate(),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(tx) = &self.cancel {
                                if ui.button("Cancel").clicked() {
                                    let _ = tx.send(());
                                }
                            } else if ui.button("Dismiss").clicked() {
                                self.status.clear();
                            }
                        });
                    });
                    if self.cancel.is_some() {
                        self.transfer(ui);
                    }
                    if self.status != "Cancelled" {
                        ScrollArea::vertical()
                            .id_salt("details")
                            .max_height(if self.failed { 100. } else { 44. })
                            .show(ui, |ui| {
                                ui.add(
                                    Label::new(RichText::new(&self.status).color(if self.failed {
                                        ui.visuals().error_fg_color
                                    } else {
                                        style::muted(ui)
                                    }))
                                    .wrap()
                                    .selectable(true),
                                );
                            });
                    }
                });
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(if small || self.s.compact { 22 } else { 36 }),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let offset = ((ui.available_width() - 840.) / 2.).max(0.);
                        ui.scope_builder(
                            UiBuilder::new().max_rect(
                                ui.available_rect_before_wrap().shrink2(vec2(offset, 0.)),
                            ),
                            |ui| {
                                ui.set_width(ui.available_width());
                                if self.page != Page::Cropper || !self.cropper.has_media() {
                                    self.header(ui);
                                }
                                if !self.error.is_empty() {
                                    ui.colored_label(ui.visuals().error_fg_color, &self.error);
                                    if ui.small_button("Dismiss").clicked() {
                                        self.error.clear()
                                    }
                                }
                                if matches!(self.page, Page::Queue | Page::History) {
                                    self.jobs(ui)
                                } else if self.page == Page::Settings {
                                    self.settings(ui)
                                } else if self.page == Page::Cropper {
                                    self.crop_page(ui)
                                } else {
                                    self.media(ui)
                                }
                            },
                        );
                    });
            });
        #[cfg(windows)]
        self.install_if_idle(ctx);
        if self.s != self.previous {
            if self.s.theme != self.previous.theme
                || self.s.compact != self.previous.compact
                || self.s.motion != self.previous.motion
            {
                self.apply_style(ctx);
                ctx.request_repaint();
            }
            self.previous.clone_from(&self.s);
            self.dirty = Some(std::time::Instant::now());
        }
        if let Some(t) = self.dirty {
            if t.elapsed().as_millis() > 350 {
                self.dirty = None;
                if let Err(e) = self.s.save() {
                    self.error = e.to_string()
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(360));
            }
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.dirty.is_some() {
            let _ = self.s.save();
        }
    }
}

#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe"]
async fn batch_after_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("jobs.json");
    let src = tmp.path().join("sample.wav");
    assert!(
        runner::command("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "sine", "-t", "1"])
            .arg(&src)
            .status()
            .await
            .unwrap()
            .success()
    );
    let (tx, rx) = mpsc::channel();
    let mut app = App::from_state(
        Settings::default(),
        Library::default(),
        Some(path.clone()),
        Bus(tx, Context::default()),
        rx,
    );
    app.page = Page::Convert;
    app.files = vec![src.display().to_string(); 2];
    app.start();
    assert_eq!(Library::load(&path).unwrap().queue.len(), 2);
    app.advance();
    app.cancel.as_ref().unwrap().send(()).unwrap();
    app.s.target = "wav".into();
    tokio::time::timeout(std::time::Duration::from_secs(12), async {
        while !app.lib.queue.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            app.events();
            app.advance();
        }
    })
    .await
    .unwrap();
    let saved = Library::load(&path).unwrap();
    assert_eq!(saved.history[1].message, "Cancelled");
    assert_eq!(
        saved.history[0]
            .output
            .as_ref()
            .unwrap()
            .file_name()
            .unwrap(),
        "sample-converted.mp3"
    );
}

#[test]
fn url_feedback_timing() {
    use eframe::egui::Event as Input;
    let ctx = Context::default();
    style::fonts(&ctx);
    let (tx, rx) = mpsc::channel();
    let mut app = App::from_state(
        Settings::default(),
        Library::default(),
        None,
        Bus(tx, ctx.clone()),
        rx,
    );
    app.apply_style(&ctx);
    let mut frame = |time: f64, events: Vec<Input>| {
        let _ = ctx.run(
            RawInput {
                events,
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 700.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.media(ui));
            },
        );
        (app.url.clone(), app.rejected.is_some())
    };
    let click = |p| {
        vec![
            Input::PointerMoved(p),
            Input::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Input::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]
    };
    frame(0., vec![]);
    frame(0.1, click(pos2(100., 55.)));
    assert_eq!(
        frame(0.2, vec![Input::Text("bad".into())]),
        ("bad".into(), false)
    );
    assert!(!frame(0.6, vec![Input::Text("x".into())]).1);
    assert!(!frame(0.8, vec![]).1);
    assert!(!frame(1.09, vec![]).1);
    assert!(frame(1.1, vec![]).1);
    assert!(!frame(3.2, vec![Input::Paste("anything".into())]).1);
    assert!(!frame(3.3, click(pos2(25., 650.))).1);
    assert!(!frame(3.69, vec![]).1);
    assert!(frame(3.7, vec![]).1);
}
