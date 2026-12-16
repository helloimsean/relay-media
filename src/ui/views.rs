use super::{App, Page, Picker, converter, downloader, style::*};
use eframe::egui::*;

fn entry(ui: &mut Ui, value: &mut String, link: bool, rejected: Option<f64>) -> bool {
    let h = ui.spacing().interact_size.y + 4.;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    let mut r = r;
    if let Some(start) = rejected
        && ui.style().animation_time > 0.
    {
        let t = ((ui.input(|i| i.time) - start) / 0.36) as f32;
        if t < 1. {
            r = r.translate(vec2(
                (t * std::f32::consts::TAU * 3.).sin() * 7. * (1. - t),
                0.,
            ));
            ui.ctx().request_repaint();
        }
    }
    let bg = ui.painter().add(Shape::Noop);
    let field = ui.put(
        r.shrink2(vec2(44., 0.)).with_max_x(r.right() - 108.),
        TextEdit::singleline(value)
            .margin(0)
            .frame(false)
            .vertical_align(Align::Center)
            .hint_text(
                RichText::new(if link {
                    "Paste a video or audio link"
                } else {
                    "Choose a folder"
                })
                .color(muted(ui)),
            ),
    );
    let outline = if rejected.is_some() && !field.changed() {
        Stroke::new(1.8_f32, ui.visuals().error_fg_color)
    } else if field.has_focus() {
        Stroke::new(1_f32, accent(ui))
    } else {
        ui.visuals().window_stroke
    };
    ui.painter()
        .set(bg, Shape::rect_filled(r, 9, ui.visuals().extreme_bg_color));
    ui.painter().rect_stroke(r, 9, outline, StrokeKind::Inside);
    icon(
        ui.painter(),
        r.left_center() + vec2(22., 0.),
        if link { Icon::Link } else { Icon::Folder },
        muted(ui),
        0.83,
    );
    let btn = Rect::from_center_size(r.right_center() - vec2(51., 0.), vec2(90., h - 12.));
    let text = if link { "Paste" } else { "Browse" };
    let resp = ui
        .interact(btn, field.id.with("action"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
    ui.painter().rect_filled(
        btn,
        6,
        if resp.hovered() || resp.has_focus() {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().window_stroke.color
        },
    );
    if link {
        icon(
            ui.painter(),
            btn.left_center() + vec2(21., 0.),
            Icon::Clipboard,
            ui.visuals().text_color(),
            0.7,
        )
    }
    ui.painter().text(
        btn.center() + vec2(if link { 10. } else { 0. }, 0.),
        Align2::CENTER_CENTER,
        text,
        weight(14.),
        ui.visuals().text_color(),
    );
    resp.clicked()
}
fn mode(ui: &mut Ui, format: &mut String) {
    ui.label(title("Media type", 15.));
    let w = ui.available_width();
    let h = ui.spacing().interact_size.y;
    let rect = Rect::from_min_size(ui.next_widget_position(), vec2(w, h));
    ui.painter()
        .rect_filled(rect, 8, ui.visuals().extreme_bg_color);
    ui.painter()
        .rect_stroke(rect, 8, ui.visuals().window_stroke, StrokeKind::Inside);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        for (audio, label, i) in [(false, "Video", Icon::Video), (true, "Audio", Icon::Audio)] {
            let on = downloader::audio(format) == audio;
            let res = hit(ui, vec2(w / 2., h), label, on);
            if res.clicked() && !on {
                *format = if audio { "mp3" } else { "mp4" }.into();
            }
            if on || res.hovered() {
                ui.painter().rect_filled(
                    res.rect.shrink(3.),
                    6,
                    if on {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().window_stroke.color
                    },
                );
            }
            let c = if on { accent(ui) } else { muted(ui) };
            if w > 170. {
                icon(ui.painter(), res.rect.center() - vec2(23., 0.), i, c, 0.75);
            }
            ui.painter().text(
                res.rect.center() + vec2(if w > 170. { 12. } else { 0. }, 0.),
                Align2::CENTER_CENTER,
                label,
                weight(14.),
                c,
            );
        }
    });
}
impl App {
    pub(super) fn sidebar(&mut self, ctx: &Context, small: bool) {
        let width = if small { 156. } else { 194. };
        SidePanel::left("navigation")
            .resizable(false)
            .exact_width(width)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.window_fill)
                    .inner_margin(14),
            )
            .show(ctx, |ui| {
                ui.add_space(17.);
                let (logo, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
                let mid = logo.left_center() + vec2(26., 0.);
                ui.painter().rect_filled(
                    Rect::from_center_size(mid, Vec2::splat(33.)),
                    9,
                    accent(ui),
                );
                icon(ui.painter(), mid, Icon::Download, ink(ui), 1.);
                ui.painter().text(
                    mid + vec2(27., -1.),
                    Align2::LEFT_CENTER,
                    "Relay",
                    weight(24.),
                    ui.visuals().text_color(),
                );
                ui.add_space(37.);
                let mut nav = |ui: &mut Ui, page, text: &str, i| {
                    let on = page == self.page;
                    let mix = if self.s.motion {
                        ui.ctx()
                            .animate_bool_with_time(ui.id().with(page as u8), on, 0.16)
                    } else {
                        u8::from(on) as f32
                    };
                    let res = hit(ui, vec2(ui.available_width(), 44.), text, on);
                    let r = res.rect;
                    let c = if on {
                        accent(ui)
                    } else if res.hovered() {
                        ui.visuals().text_color()
                    } else {
                        muted(ui)
                    };
                    if mix > 0. || res.hovered() {
                        ui.painter().rect_filled(
                            r,
                            8,
                            if on {
                                ui.visuals().window_fill.lerp_to_gamma(c, 0.12 * mix)
                            } else {
                                ui.visuals().extreme_bg_color
                            },
                        );
                    }
                    icon(ui.painter(), r.left_center() + vec2(23., 0.), i, c, 0.89);
                    ui.painter().text(
                        r.left_center() + vec2(43., 0.),
                        Align2::LEFT_CENTER,
                        text,
                        weight(15.),
                        c,
                    );
                    if res.clicked() {
                        self.page = page;
                    }
                };
                nav(ui, Page::Download, "Download", Icon::Download);
                nav(ui, Page::Convert, "Convert", Icon::Convert);
                nav(ui, Page::Cropper, "Cropper", Icon::Crop);
                nav(
                    ui,
                    Page::Queue,
                    &if self.lib.queue.is_empty() {
                        "Queue".into()
                    } else {
                        format!("Queue  {}", self.lib.queue.len())
                    },
                    Icon::Queue,
                );
                nav(ui, Page::History, "History", Icon::History);
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    nav(ui, Page::Settings, "Settings", Icon::Gear);
                    rule(ui);
                });
            });
    }
    pub(super) fn header(&self, ui: &mut Ui) {
        let (name, hint) = match self.page {
            Page::Download => ("Download", "Save video or audio from a link."),
            Page::Cropper => ("Cropper", "Drag the edges to crop an image or video."),
            Page::Convert => ("Convert", "Change the format of a local media file."),
            Page::Queue => ("Queue", "Jobs run one at a time in the order shown."),
            Page::History => ("History", "Open recent files or their output folders."),
            Page::Settings => ("Settings", "Customize Relay and manage your media tools."),
        };
        let origin = ui.next_widget_position();
        ui.label(title(name, 30.));
        if !self.s.compact && self.page != Page::Settings && ui.ctx().screen_rect().height() > 560.
        {
            ui.colored_label(muted(ui), hint);
        }
        if self.page != Page::Settings && ui.available_width() > 480. {
            let end = origin
                + vec2(
                    ui.available_width() - 3.,
                    if self.s.compact || ui.ctx().screen_rect().height() <= 560. {
                        22.
                    } else {
                        34.
                    },
                );
            let pulse = if self.cancel.is_some() && self.s.motion {
                ui.input(|i| (i.time * 4.) as f32)
            } else {
                0.
            };
            let short = self.s.compact || ui.ctx().screen_rect().height() <= 560.;
            for n in 0..38 {
                let x = n as f32;
                let mag = (1. - ((x - 18.) / 20.).abs()).powf(1.4);
                let height = 4.
                    + (if short { 0.7 } else { 1. })
                        * mag
                        * (12. + 36. * (x * 1.91 + pulse).sin().abs());
                let c = ui
                    .visuals()
                    .panel_fill
                    .lerp_to_gamma(accent(ui), 0.2 + mag * 0.8);
                ui.painter().rect_filled(
                    Rect::from_center_size(end - vec2(x * 5., 0.), vec2(2.8, height)),
                    2,
                    c,
                );
            }
        }
        ui.add_space(if self.s.compact { 4. } else { 15. });
        rule(ui);
        ui.add_space(if self.s.compact { 4. } else { 13. });
    }
    fn drop_area(&mut self, ui: &mut Ui) {
        let filled = !self.files.is_empty();
        let text = if filled {
            "Change selection"
        } else {
            "Browse files"
        };
        let res = hit(
            ui,
            vec2(
                ui.available_width(),
                if self.s.compact { 95. } else { 134. },
            ),
            text,
            false,
        );
        let r = res.rect;
        let hover = res.hovered() || ui.input(|i| !i.raw.hovered_files.is_empty());
        let a = accent(ui);
        ui.painter().rect_filled(
            r,
            12,
            ui.visuals()
                .panel_fill
                .lerp_to_gamma(a, if hover { 0.11 } else { 0.04 }),
        );
        let outline = if hover {
            a
        } else {
            ui.visuals().panel_fill.lerp_to_gamma(a, 0.43)
        };
        ui.painter()
            .rect_stroke(r, 12, Stroke::new(1_f32, outline), StrokeKind::Inside);
        let mid = r.center();
        let offset = if self.s.compact { 0. } else { 11. };
        if !self.s.compact {
            icon(ui.painter(), mid - vec2(0., 35.), Icon::Upload, a, 1.15);
        }
        let summary = format!("{} files selected", self.files.len());
        let file = if self.files.len() > 1 {
            &summary
        } else {
            std::path::Path::new(self.files.first().map(String::as_str).unwrap_or(""))
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Drop media files here")
        };
        let mut job =
            text::LayoutJob::simple_singleline(file.into(), weight(17.), ui.visuals().text_color());
        job.wrap.max_width = r.width() - 25.;
        job.wrap.max_rows = 1;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            mid + vec2(-galley.size().x / 2., offset - 20.),
            galley,
            ui.visuals().text_color(),
        );
        ui.painter().text(
            mid + vec2(0., offset + 18.),
            Align2::CENTER_CENTER,
            text,
            weight(15.),
            a,
        );
        if res.clicked() {
            self.bus.pick(Picker::Source)
        }
        if filled {
            res.on_hover_text(
                self.files
                    .iter()
                    .take(10)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    }
    pub(super) fn media(&mut self, ui: &mut Ui) {
        let local = self.page == Page::Convert;
        let gap = if self.s.compact || ui.ctx().screen_rect().height() <= 560. {
            6.
        } else {
            18.
        };
        if local {
            self.drop_area(ui);
            ui.add_space(gap);
            ui.columns(2, |cols| {
                choice(
                    &mut cols[0],
                    "Convert to",
                    &mut self.s.target,
                    converter::TARGETS,
                );
                choice(
                    &mut cols[1],
                    "Quality",
                    &mut self.s.preset,
                    &["High", "Medium", "Fast"],
                );
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(title("Media URL", 15.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link("Supported sites").clicked() {
                        self.show_sites = true;
                    }
                });
            });
            Window::new("Supported sites")
                .open(&mut self.show_sites)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Direct audio and video files, plus media posts from these sites");
                    ScrollArea::vertical().max_height(330.).show(ui, |ui| {
                        Grid::new("sites").striped(true).show(ui, |ui| {
                            for (name, domains) in downloader::SITES {
                                ui.strong(*name);
                                ui.label(domains.join(", "));
                                ui.end_row();
                            }
                        });
                    });
                });
            if entry(ui, &mut self.url, true, self.rejected) {
                match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    Ok(t) => self.url = t.trim().into(),
                    Err(e) => self.error = e.to_string(),
                }
            }
            self.metadata(ui);
            ui.add_space(gap * 0.4);
            if let Some(g) = &mut self.gallery {
                g.draw(ui);
            } else if !self.gallery_error || self.validate_at.is_some() {
                switch(ui, "Timestamp", &mut self.timestamp, true);
                let open = if self.s.motion {
                    ui.ctx()
                        .animate_bool_with_time(ui.id().with("timestamp"), self.timestamp, 0.22)
                } else {
                    u8::from(self.timestamp) as f32
                };
                if open > 0. {
                    let height = ui.spacing().interact_size.y + 12.;
                    let (rect, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), height * open),
                        Sense::hover(),
                    );
                    ui.scope_builder(
                        UiBuilder::new().max_rect(rect.with_min_y(rect.bottom() - height)),
                        |ui| {
                            ui.shrink_clip_rect(rect);
                            if !self.timestamp {
                                ui.disable();
                            }
                            ui.columns(2, |cols| {
                                for (col, (label, value, hint)) in cols.iter_mut().zip([
                                    ("Start", &mut self.start_at, "0:00"),
                                    ("End", &mut self.end_at, "End of media"),
                                ]) {
                                    col.horizontal(|ui| {
                                        ui.label(label);
                                        ui.add(
                                            TextEdit::singleline(value)
                                                .hint_text(hint)
                                                .desired_width(ui.available_width()),
                                        )
                                        .on_hover_text("Seconds, MM:SS or HH:MM:SS");
                                    });
                                }
                            });
                        },
                    );
                }
                ui.add_space(gap * 0.4);
                ui.columns(3, |cols| {
                    mode(&mut cols[0], &mut self.s.format);
                    let audio = downloader::audio(&self.s.format);
                    choice(
                        &mut cols[1],
                        "Format",
                        &mut self.s.format,
                        if audio {
                            &downloader::FORMATS[4..]
                        } else {
                            &downloader::FORMATS[..4]
                        },
                    );
                    if !audio {
                        choice(
                            &mut cols[2],
                            "Resolution limit",
                            &mut self.s.quality,
                            &["Best", "4K", "1440p", "1080p", "720p", "480p"],
                        )
                    } else if matches!(self.s.format.as_str(), "wav" | "flac") {
                        cols[2].label(title("Audio quality", 15.));
                        cols[2].add_enabled(
                            false,
                            Button::new("Lossless").min_size(vec2(
                                cols[2].available_width(),
                                cols[2].spacing().interact_size.y,
                            )),
                        );
                    } else {
                        choice(
                            &mut cols[2],
                            "Audio bitrate",
                            &mut self.s.rate,
                            &["320", "256", "192", "128"],
                        )
                    }
                });
            }
        }
        ui.add_space(gap);
        if local {
            if converter::supports_size(&self.s.target) {
                toggle(ui, "Limit file size", &mut self.s.limit);
                if self.s.limit {
                    ui.horizontal(|ui| {
                        ui.label("Per file");
                        for n in [10, 25, 50] {
                            ui.selectable_value(&mut self.s.mb, n, format!("{n} MB"));
                        }
                        ui.add(
                            DragValue::new(&mut self.s.mb)
                                .prefix("Custom  ")
                                .range(1..=100000)
                                .suffix(" MB"),
                        );
                    });
                }
            }
            toggle(ui, "Save beside the source file", &mut self.s.same);
        }
        if !local || !self.s.same {
            ui.label(title("Output folder", 15.));
            if entry(
                ui,
                if local {
                    &mut self.s.convert
                } else {
                    &mut self.s.download
                },
                false,
                None,
            ) {
                self.bus.pick(if local {
                    Picker::Convert
                } else {
                    Picker::Download
                })
            }
        }
        ui.add_space(gap + 4.);
        rule(ui);
        ui.add_space(10.);
        let invalid = if local && self.files.is_empty() {
            Some("Choose a file first.")
        } else if !local && self.url.trim().is_empty() {
            Some("Enter a media URL.")
        } else if !local && (self.unsupported || self.waiting_gallery()) {
            Some("")
        } else if !local && self.gallery.as_ref().is_some_and(|g| g.count() == 0) {
            Some("Choose at least one slide.")
        } else if !local
            && self.gallery.is_none()
            && self.timestamp
            && downloader::Clip::parse(&self.start_at, &self.end_at).is_none()
        {
            Some("Enter a valid range (MM:SS).")
        } else if (local && !self.s.same && self.s.convert.trim().is_empty())
            || (!local && self.s.download.trim().is_empty())
        {
            Some("Choose an output folder.")
        } else {
            None
        };
        {
            ui.horizontal(|ui| {
                let (text, i) = if local {
                    ("Convert file", Icon::Convert)
                } else {
                    ("Start download", Icon::Download)
                };
                let text = if !self.lib.queue.is_empty() || self.lib.paused {
                    "Add to queue"
                } else if local && self.files.len() > 1 {
                    "Convert batch"
                } else {
                    text
                };
                let ready = invalid.is_none() && !self.checking;
                let status = if self.checking {
                    "Checking tools…"
                } else if ready {
                    "Ready"
                } else {
                    invalid.unwrap()
                };
                let color = if ready { success(ui) } else { muted(ui) };
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width() - 194., 46.), Sense::hover());
                if !status.is_empty() {
                    ui.painter()
                        .circle_filled(r.left_center() + vec2(5., 0.), 3.5, color);
                    ui.painter().text(
                        r.left_center() + vec2(18., 0.),
                        Align2::LEFT_CENTER,
                        status,
                        FontId::proportional(14.),
                        color,
                    );
                }
                if ui
                    .add_enabled_ui(ready, |ui| action(ui, vec2(180., 46.), text, i, true))
                    .inner
                    .clicked()
                {
                    self.start();
                }
            });
        }
    }
    pub(super) fn settings(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 5.;
        ui.label(title("Color theme", 17.));
        ui.columns(5, |cols| {
            for (u, name) in cols
                .iter_mut()
                .zip(["Ember", "Midnight", "Dark", "Light", "Mocha"])
            {
                let on = self.s.theme == name;
                let res = hit(
                    u,
                    vec2(u.available_width(), if self.s.compact { 44. } else { 58. }),
                    name,
                    on,
                );
                let [bg, _, _, _, a, _] = palette(name);
                let r = res.rect;
                u.painter().rect_filled(r, 9, bg);
                u.painter().rect_stroke(
                    r,
                    9,
                    if on || res.hovered() {
                        Stroke::new(1.5_f32, accent(u))
                    } else {
                        u.visuals().window_stroke
                    },
                    StrokeKind::Inside,
                );
                let narrow = r.width() < 109.;
                let center = if narrow {
                    r.center() - vec2(0., 10.)
                } else {
                    r.left_center() + vec2(20., 0.)
                };
                u.painter().circle_filled(center, 9., a);
                if on {
                    icon(u.painter(), center, Icon::Check, bg, 0.62);
                }
                u.painter().text(
                    if narrow {
                        r.center() + vec2(0., 10.)
                    } else {
                        center + vec2(16., 0.)
                    },
                    if narrow {
                        Align2::CENTER_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    },
                    name,
                    weight(14.),
                    if name == "Light" {
                        rgb(0x162032)
                    } else {
                        C::WHITE
                    },
                );
                if res.clicked() {
                    self.s.theme = name.into();
                }
            }
        });
        toggle(ui, "Compact spacing", &mut self.s.compact);
        toggle(ui, "Interface animations", &mut self.s.motion);
        rule(ui);
        ui.add_space(4.);
        ui.label(title("Behavior", 17.));
        #[cfg(windows)]
        {
            if toggle(ui, "Launch on Windows startup", &mut self.s.startup)
                && let Err(e) = crate::windows::startup(self.s.startup)
            {
                self.s.startup = !self.s.startup;
                self.error = e.to_string();
            }
            toggle(ui, "Close to system tray", &mut self.s.tray);
            toggle(ui, "Windows notifications", &mut self.s.notify);
        }
        toggle(ui, "Open output folder after saving", &mut self.s.reveal);
        toggle(ui, "Update yt-dlp on launch", &mut self.s.auto_update);
        #[cfg(windows)]
        {
            toggle(
                ui,
                "Automatically update Relay on launch",
                &mut self.s.update_relay,
            );
            ui.colored_label(
                muted(ui),
                format!(
                    "Relay {}   ·   {}",
                    env!("CARGO_PKG_VERSION"),
                    self.updater.status
                ),
            );
        }
        rule(ui);
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(title("Media tools", 17.));
                let ff = self.versions[1]
                    .strip_prefix("ffmpeg version ")
                    .and_then(|v| v.split(['-', ' ']).next())
                    .unwrap_or("Unavailable");
                let yt = if self.versions[0].starts_with(|c: char| c.is_ascii_digit()) {
                    &self.versions[0]
                } else {
                    "Unavailable"
                };
                ui.colored_label(
                    muted(ui),
                    if self.checking {
                        "Checking tools…".into()
                    } else {
                        format!("yt-dlp  {yt}      /      FFmpeg  {ff}")
                    },
                )
                .on_hover_text(self.versions[..2].join("\n"));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.checking && self.cancel.is_none(),
                        Button::new("Check for updates"),
                    )
                    .on_hover_text("Update yt-dlp and refresh both version numbers")
                    .clicked()
                {
                    self.check(true);
                }
            });
        });
        if !self.checking && !self.versions[2].is_empty() {
            ui.label(&self.versions[2]);
        }
    }
}
