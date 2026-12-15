use super::{App, Event, Page, style::*};
use eframe::egui::*;
use std::time::Duration;

impl App {
    pub(super) fn reset_probe(&mut self) {
        self.probe_url = self.url.clone();
        self.probe_id += 1;
        self.validate_at = None;
        self.probe_done = false;
        self.pending_download = false;
        self.preview = None;
        self.rejected = None;
        if let Some(task) = self.probe.take() {
            task.abort();
        }
    }
    pub(super) fn validate_link(&mut self) {
        self.validate_at = None;
        if !self.url.trim().is_empty() && self.probe.is_none() {
            if crate::downloader::valid(&self.url) {
                let id = self.probe_id;
                let bus = self.bus.clone();
                let url = self.url.trim().to_owned();
                self.probe = Some(tokio::spawn(async move {
                    let result =
                        tokio::time::timeout(Duration::from_secs(24), crate::preview::fetch(&url))
                            .await;
                    let rejected =
                        matches!(&result,Ok(Err(e)) if e.kind()==std::io::ErrorKind::Unsupported);
                    bus.send(Event::Preview(
                        id,
                        result.ok().and_then(Result::ok),
                        rejected,
                    ));
                }));
            } else if self.rejected.is_none() {
                self.rejected = Some(self.bus.1.input(|i| i.time));
                self.bus.1.request_repaint();
            }
        }
    }
    pub(super) fn metadata(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        if self.probe_url != self.url {
            self.reset_probe();
            if !self.url.trim().is_empty() {
                self.validate_at = Some(now + 1.5);
            }
        }
        if let Some(deadline) = self.validate_at {
            if now >= deadline {
                self.validate_link();
            } else {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(deadline - now));
            }
        }
        if self.rejected.is_some() {
            let red = ui.visuals().error_fg_color;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                ui.painter()
                    .circle_stroke(r.center(), 7.5, Stroke::new(1.6_f32, red));
                ui.painter()
                    .text(r.center(), Align2::CENTER_CENTER, "!", weight(13.), red);
                ui.colored_label(red, "This link is not supported, sorry!");
            });
            return;
        }
        if let Some((p, tex)) = &self.preview {
            ui.horizontal(|ui| {
                if let Some(tex) = tex {
                    ui.image((tex.id(), vec2(120., 68.)));
                }
                ui.vertical(|ui| {
                    ui.add(Label::new(title(&p.title, 16.)).truncate())
                        .on_hover_text(&p.title);
                    ui.add(Label::new(RichText::new(&p.detail).color(muted(ui))).truncate())
                        .on_hover_text(&p.detail);
                });
            });
        } else if self.probe.is_some() {
            ui.colored_label(
                muted(ui),
                if self.probe_done {
                    "Preview unavailable. You can still try downloading."
                } else {
                    "Looking up media…"
                },
            );
        }
    }
    pub(super) fn activity(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(24.), Sense::hover());
        let a = if self.s.theme == "Ember" && self.job == Page::Convert {
            rgb(0x13c292)
        } else {
            accent(ui)
        };
        let phase = if self.s.motion {
            ui.input(|i| (i.time * 0.86).fract() as f32)
        } else {
            0.
        };
        let center = r.center();
        ui.painter().circle_stroke(
            center,
            11.,
            Stroke::new(2_f32, ui.visuals().window_stroke.color),
        );
        let arc = (0..24)
            .map(|i| center + Vec2::angled((phase + i as f32 / 45.) * std::f32::consts::TAU) * 11.)
            .collect();
        ui.painter().add(Shape::line(arc, Stroke::new(2_f32, a)));
        icon(
            ui.painter(),
            center + vec2(0., (phase * std::f32::consts::TAU).sin() * 1.3),
            if self.job == Page::Download {
                Icon::Download
            } else {
                Icon::Convert
            },
            a,
            0.58,
        );
    }
    pub(super) fn transfer(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.), Sense::hover());
        let a = if self.s.theme == "Ember" && self.job == Page::Convert {
            rgb(0x13c292)
        } else {
            accent(ui)
        };
        let p = ui.painter();
        p.rect_filled(r, 4, ui.visuals().window_stroke.color);
        let progress = if self.s.motion {
            ui.ctx()
                .animate_value_with_time(ui.id().with("progress"), self.progress, 0.18)
        } else {
            self.progress
        };
        let w = r.width() * progress;
        if w > 0. {
            p.rect_filled(r.with_max_x(r.left() + w), 4, a);
        }
        if self.s.motion {
            let phase = ui.input(|i| (i.time * 0.65).fract() as f32);
            let track = if w < 1. { r.width() } else { w };
            let clip = p.with_clip_rect(r.with_max_x(r.left() + track));
            for j in 0..35 {
                let x = r.left() + (track + 80.) * phase - 2. * j as f32;
                let c = if w < 1. { a } else { C::WHITE };
                clip.rect_filled(
                    Rect::from_min_size(pos2(x, r.top()), vec2(2., r.height())),
                    0,
                    c.gamma_multiply((1. - j as f32 / 35.) * 0.55),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
    pub(super) fn jobs(&mut self, ui: &mut Ui) {
        let history = self.page == Page::History;
        let active = usize::from(self.cancel.is_some());
        let mut changed = false;
        ui.horizontal(|ui| {
            if history {
                ui.label(format!("{} recent jobs", self.lib.history.len()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(!self.lib.history.is_empty(), Button::new("Clear history"))
                        .on_hover_text("Keeps saved files")
                        .clicked()
                    {
                        self.lib.history.clear();
                        changed = true;
                    }
                });
            } else {
                ui.label(format!(
                    "{} waiting",
                    self.lib.queue.len().saturating_sub(active)
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(if self.lib.paused {
                            "Resume queue"
                        } else if active == 1 {
                            "Pause after current"
                        } else {
                            "Pause queue"
                        })
                        .clicked()
                    {
                        self.lib.paused = !self.lib.paused;
                        changed = true;
                    }
                });
            }
        });
        if history {
            if self.lib.history.is_empty() {
                ui.add_space(24.);
                ui.colored_label(
                    muted(ui),
                    "Finished downloads and conversions will appear here.",
                );
            }
            for (idx, item) in self.lib.history.iter().enumerate() {
                rule(ui);
                ui.push_id(idx, |ui| {
                    let path = item.output.as_ref();
                    if !item.error.is_empty() {
                        ui.collapsing("Show error", |ui| {
                            ui.add(Label::new(&item.error).wrap().selectable(true));
                        });
                    }
                    let name = path
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or(&item.name);
                    ui.add(Label::new(title(name, 16.)).truncate())
                        .on_hover_text(
                            path.map(|p| p.display().to_string())
                                .unwrap_or_else(|| name.into()),
                        );
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            if path.is_some() {
                                success(ui)
                            } else if item.message == "Failed" {
                                ui.visuals().error_fg_color
                            } else {
                                muted(ui)
                            },
                            &item.message,
                        );
                        ui.colored_label(
                            muted(ui),
                            if item.cropped {
                                "Crop"
                            } else if item.convert {
                                "Conversion"
                            } else {
                                "Download"
                            },
                        );
                        if let Some(path) = path {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let folder = ui.button("Open folder").clicked();
                                let open_file = ui.button("Open file").clicked();
                                if open_file || folder {
                                    let path = path.clone();
                                    let bus = self.bus.clone();
                                    tokio::task::spawn_blocking(move || {
                                        if let Err(e) = crate::runner::history_target(&path, folder)
                                            .and_then(open::that_detached)
                                        {
                                            bus.send(Event::Error(e.to_string()));
                                        }
                                    });
                                }
                            });
                        }
                    });
                });
            }
        } else {
            if self.lib.queue.is_empty() {
                ui.add_space(24.);
                ui.colored_label(
                    muted(ui),
                    "Start a download or select files in Convert to fill your queue.",
                );
            }
            let mut remove = None;
            let mut promote = None;
            for (idx, j) in self.lib.queue.iter().enumerate() {
                rule(ui);
                ui.push_id(idx, |ui| {
                    ui.add(Label::new(title(&j.name, 16.)).truncate())
                        .on_hover_text(&j.input);
                    ui.horizontal(|ui| {
                        let running = idx < active;
                        ui.colored_label(
                            if running { accent(ui) } else { muted(ui) },
                            if running { "Running" } else { "Waiting" },
                        );
                        ui.label(format!(
                            "{}  ·  {}{}",
                            if j.crop.is_some() {
                                "Crop"
                            } else if j.convert {
                                "Convert"
                            } else {
                                "Download"
                            },
                            j.format().to_uppercase(),
                            j.clip
                                .map_or_else(String::new, |c| format!("  ·  {} s", c.range()))
                        ));
                        if !running {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Remove").clicked() {
                                    remove = Some(idx)
                                }
                                if idx > active && ui.button("Move up").clicked() {
                                    promote = Some(idx)
                                }
                            });
                        }
                    });
                });
            }
            if let Some(idx) = remove {
                self.lib.queue.remove(idx);
                changed = true;
            }
            if let Some(idx) = promote {
                self.lib.queue.swap(idx, idx - 1);
                changed = true;
            }
        }
        if changed {
            self.save_jobs();
            ui.ctx().request_repaint();
        }
    }
}
