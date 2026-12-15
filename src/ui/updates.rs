use super::{App, Event};
use crate::update::Ready;
use eframe::egui::{Context, TopBottomPanel, ViewportCommand};
use std::{
    io,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Updater {
    pub(super) status: String,
    pub(super) closing: bool,
    ready: Option<Ready>,
    idle_since: Option<Instant>,
}
const GRACE: Duration = Duration::from_secs(10);
impl Updater {
    pub(super) fn receive(&mut self, result: io::Result<Option<Ready>>, enabled: bool) {
        self.status = match result {
            _ if !enabled => "Automatic updates off".into(),
            Ok(None) => "Up to date".into(),
            Ok(Some(update)) => {
                let msg = format!("Version {} ready", update.version);
                self.ready = Some(update);
                msg
            }
            Err(e) => format!("Could not check for updates: {e}"),
        };
    }
    fn countdown(&mut self, idle: bool, now: Instant) -> Option<Duration> {
        if !idle {
            self.idle_since = None;
            return None;
        }
        Some(GRACE.saturating_sub(now.duration_since(*self.idle_since.get_or_insert(now))))
    }
}

impl App {
    pub(super) fn setup_windows(&mut self) {
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            if let Err(e) = crate::shortcut::register() {
                bus.send(Event::Error(format!(
                    "Could not create the Start menu shortcut: {e}"
                )))
            }
        });
        if self.s.update_relay {
            self.updater.status = "Checking GitHub…".into();
            let bus = self.bus.clone();
            std::thread::spawn(move || bus.send(Event::Release(crate::update::check())));
        } else {
            self.updater.status = "Automatic updates off".into();
        }
    }
    fn idle_for_update(&self) -> bool {
        self.cancel.is_none()
            && !self.pending_download
            && self.lib.queue.is_empty()
            && !self.checking
    }
    pub(super) fn update_banner(&mut self, ctx: &Context) {
        let Some(update) = &self.updater.ready else {
            return;
        };
        let version = update.version.clone();
        let wait = self
            .updater
            .countdown(self.idle_for_update(), Instant::now());
        TopBottomPanel::top("app update").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Later").clicked() {
                    self.updater.ready = None;
                    self.updater.status = "Deferred until next launch".into();
                }
                if let Some(left) = wait {
                    ui.label(format!(
                        "Relay {version} will install and close in {:.0} s.",
                        left.as_secs_f32().ceil()
                    ));
                    ctx.request_repaint_after(Duration::from_millis(250));
                } else {
                    ui.label(format!(
                        "Relay {version} is ready. Waiting for jobs to finish."
                    ));
                }
            });
        });
    }
    pub(super) fn install_if_idle(&mut self, ctx: &Context) {
        if !self.s.update_relay {
            self.updater.ready = None;
            self.updater.status = "Automatic updates off".into();
            return;
        }
        if !self.previous.update_relay {
            self.updater.status = "Will check at next launch".into();
        }
        // Recheck after drawing the form: a click can enqueue work in this very frame.
        if self.updater.ready.is_none()
            || self
                .updater
                .countdown(self.idle_for_update(), Instant::now())
                != Some(Duration::ZERO)
        {
            return;
        }
        let ready = self.updater.ready.take().unwrap();
        match ready.install() {
            Ok(()) => {
                self.updater.closing = true;
                self.quit.store(true, Ordering::Release);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(e) => {
                self.updater.status = "Installation failed".into();
                self.error = format!("Relay stayed open. Could not install the update: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_resets_idle_countdown() {
        let mut state = Updater::default();
        let start = Instant::now();
        assert_eq!(state.countdown(true, start), Some(GRACE));
        assert_eq!(state.countdown(false, start + GRACE), None);
        assert_eq!(state.countdown(true, start + GRACE), Some(GRACE));
        assert_eq!(
            state.countdown(true, start + 2 * GRACE),
            Some(Duration::ZERO)
        );
    }
    #[test]
    fn busy_and_paused_jobs_prevent_close() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut app = App::from_state(
            Default::default(),
            Default::default(),
            None,
            super::super::Bus(tx, Context::default()),
            rx,
        );
        assert!(app.idle_for_update());
        app.cancel = Some(tokio::sync::watch::channel(()).0);
        assert!(!app.idle_for_update());
        app.cancel = None;
        app.checking = true;
        assert!(!app.idle_for_update());
        app.checking = false;
        app.lib.queue.push_back(crate::library::Job {
            name: "test".into(),
            input: "demo.mp4".into(),
            convert: true,
            clip: None,
            crop: None,
            settings: app.s.clone(),
        });
        assert!(!app.idle_for_update());
        app.lib.paused = true;
        assert!(!app.idle_for_update());
        app.lib.queue.clear();
        assert!(app.idle_for_update());
    }
}
