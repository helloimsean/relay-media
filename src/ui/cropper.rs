use super::{App, Job, Picker, style::*};
use crate::crop::{self, Area, Media, THUMB};
use eframe::egui::*;
use std::{io, path::PathBuf};
use tokio::sync::oneshot;

struct Task<T>(
    tokio::task::JoinHandle<()>,
    oneshot::Receiver<io::Result<T>>,
);
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}
fn spawn<T: Send + 'static>(
    ctx: &Context,
    f: impl Future<Output = io::Result<T>> + Send + 'static,
) -> Task<T> {
    let ctx = ctx.clone();
    let (tx, rx) = oneshot::channel();
    Task(
        tokio::spawn(async move {
            let _ = tx.send(f.await);
            ctx.request_repaint();
        }),
        rx,
    )
}
fn poll<T>(task: &mut Option<Task<T>>) -> Option<io::Result<T>> {
    let result = match task.as_mut()?.1.try_recv() {
        Ok(r) => r,
        Err(oneshot::error::TryRecvError::Empty) => return None,
        Err(_) => Err(io::Error::other("Preview interrupted")),
    };
    *task = None;
    Some(result)
}
#[derive(Default)]
pub(super) struct Editor {
    path: PathBuf,
    loading: Option<Task<(Media, Vec<u8>)>>,
    loaded: Option<Canvas>,
    error: String,
}
struct Canvas {
    media: Media,
    texture: TextureHandle,
    selection: Rect,
    drag: Option<(Pos2, Rect, [i8; 2])>,
    position: f64,
    player: Option<crate::playback::Player>,
    volume: u8,
    muted: bool,
    resume: bool,
    seek: Option<Task<Vec<u8>>>,
    strip: Option<Task<Vec<u8>>>,
    first: u32,
    thumbs: Vec<TextureHandle>,
}
fn texture(ctx: &Context, size: [usize; 2], data: &[u8]) -> TextureHandle {
    ctx.load_texture(
        "crop",
        ColorImage::from_rgba_unmultiplied(size, data),
        TextureOptions::LINEAR,
    )
}
impl Editor {
    pub(super) fn has_media(&self) -> bool {
        self.loaded.is_some()
    }
    pub(super) fn pause(&mut self) {
        if let Some(view) = &mut self.loaded {
            view.player = None;
            view.resume = false;
        }
    }
    pub(super) fn load(&mut self, file: String, ctx: &Context) {
        let path = PathBuf::from(file);
        *self = Self {
            path: path.clone(),
            loading: Some(spawn(ctx, async move {
                let path = path.canonicalize()?;
                let media = crop::inspect(&path).await?;
                let frame = crop::frames(&path, 0, media.preview, 1).await?;
                Ok((media, frame))
            })),
            ..Default::default()
        };
    }
    fn update(&mut self, ctx: &Context) {
        if let Some(result) = poll(&mut self.loading) {
            match result {
                Ok((media, data)) => {
                    self.loaded = Some(Canvas {
                        texture: texture(ctx, media.preview, &data),
                        media,
                        selection: UNIT,
                        drag: None,
                        position: 0.,
                        player: None,
                        volume: 100,
                        muted: false,
                        resume: false,
                        seek: None,
                        strip: None,
                        first: u32::MAX,
                        thumbs: vec![],
                    })
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        let Some(view) = &mut self.loaded else { return };
        let gain = view.gain();
        if let Some(player) = &mut view.player {
            match player.tick(&mut view.position, gain) {
                Ok(Some(bytes)) => view.texture.set(
                    ColorImage::from_rgba_unmultiplied(view.media.preview, &bytes),
                    TextureOptions::LINEAR,
                ),
                Ok(None) => {}
                Err(e) => {
                    self.error = e.to_string();
                    view.player = None;
                }
            }
            if view.position >= view.media.duration {
                view.position = view.media.duration;
                view.player = None;
            }
        }
        if let Some(result) = poll(&mut view.seek) {
            match result {
                Ok(bytes) => {
                    view.texture = texture(ctx, view.media.preview, &bytes);
                    self.error.clear()
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if let Some(result) = poll(&mut view.strip) {
            match result {
                Ok(data) => {
                    view.thumbs = data
                        .as_chunks::<{ THUMB[0] * THUMB[1] * 4 }>()
                        .0
                        .iter()
                        .map(|b| texture(ctx, THUMB, b))
                        .collect()
                }
                Err(e) => self.error = e.to_string(),
            }
        }
    }
}
const UNIT: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(1., 1.),
};
impl Canvas {
    fn area(&self) -> Area {
        let step = if self.media.seconds > 0 { 2 } else { 1 };
        let axis = |lo: f32, hi: f32, d: u32| {
            let n = d / step;
            let x = ((lo * n as f32).round() as u32).min(n.saturating_sub(1));
            let end = ((hi * n as f32).round() as u32).max(x + 1).min(n);
            (x * step, (end - x) * step)
        };
        let (x, w) = axis(
            self.selection.left(),
            self.selection.right(),
            self.media.size[0],
        );
        let (y, h) = axis(
            self.selection.top(),
            self.selection.bottom(),
            self.media.size[1],
        );
        Area { x, y, w, h }
    }
    fn draw(&mut self, ui: &mut Ui) {
        let height = (ui.ctx().screen_rect().height()
            - if self.media.seconds > 0 { 297. } else { 184. })
        .clamp(190., 800.);
        let (outer, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::drag());
        let size = vec2(self.media.size[0] as f32, self.media.size[1] as f32);
        let image = Rect::from_center_size(
            outer.center(),
            size * ((outer.width() - 26.) / size.x).min((height - 26.) / size.y),
        );
        let transform = emath::RectTransform::from_to(UNIT, image);
        let rect = transform.transform_rect(self.selection);
        let edge = |p: Pos2| {
            let axis = |x: f32, a: f32, b: f32| {
                if (x - a).abs() < 10. && (x - a).abs() <= (x - b).abs() {
                    -1
                } else if (x - b).abs() < 10. {
                    1
                } else {
                    0
                }
            };
            [
                axis(p.x, rect.left(), rect.right()),
                axis(p.y, rect.top(), rect.bottom()),
            ]
        };
        if let Some(p) = response
            .hover_pos()
            .filter(|p| rect.expand(10.).contains(*p))
        {
            ui.ctx().set_cursor_icon(match edge(p) {
                [0, 0] => CursorIcon::Grab,
                [0, _] => CursorIcon::ResizeVertical,
                [_, 0] => CursorIcon::ResizeHorizontal,
                [x, y] if x == y => CursorIcon::ResizeNwSe,
                _ => CursorIcon::ResizeNeSw,
            });
        }
        if response.drag_started()
            && let Some(p) = ui
                .input(|i| i.pointer.press_origin())
                .filter(|p| rect.expand(10.).contains(*p))
        {
            self.drag = Some((p, self.selection, edge(p)));
        }
        if response.drag_stopped() {
            self.drag = None;
        }
        if let Some((origin, mut r, edges)) = self.drag
            && let Some(p) = response.interact_pointer_pos()
        {
            let delta = (p - origin) / image.size();
            if edges == [0, 0] {
                r = r.translate(delta.clamp(-r.min.to_vec2(), UNIT.max - r.max));
            } else {
                for i in 0..2 {
                    let min = (24. / image.size()[i]).min(1.).min(r.size()[i]);
                    match edges[i] {
                        -1 => r.min[i] = (r.min[i] + delta[i]).clamp(0., (r.max[i] - min).max(0.)),
                        1 => r.max[i] = (r.max[i] + delta[i]).clamp((r.min[i] + min).min(1.), 1.),
                        _ => (),
                    }
                }
            }
            self.selection = r;
        }
        let p = ui.painter();
        p.rect_filled(outer, 10, Color32::from_rgb(13, 15, 19));
        p.image(self.texture.id(), image, UNIT, Color32::WHITE);
        let r = transform.transform_rect(self.selection);
        for shade in [
            image.with_max_y(r.top()),
            image.with_min_y(r.bottom()),
            r.with_min_x(image.left()).with_max_x(r.left()),
            r.with_max_x(image.right()).with_min_x(r.right()),
        ] {
            p.rect_filled(shade, 0, Color32::from_black_alpha(166));
        }
        if self.player.is_some() && !response.hovered() && !response.dragged() {
            return;
        }
        for t in [1. / 3., 2. / 3.] {
            let mid = r.min + r.size() * t;
            let line = Stroke::new(1_f32, Color32::from_white_alpha(125));
            p.vline(mid.x, r.y_range(), line);
            p.hline(r.x_range(), mid.y, line);
        }
        p.rect_stroke(
            r,
            0,
            Stroke::new(1.4_f32, Color32::WHITE),
            StrokeKind::Middle,
        );
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let corner = r.center() + r.size() * vec2(x, y) * 0.5;
                let len = 16_f32.min(r.width() * 0.45).min(r.height() * 0.45);
                p.add(Shape::line(
                    vec![
                        corner - vec2(x * len, 0.),
                        corner,
                        corner - vec2(0., y * len),
                    ],
                    Stroke::new(4_f32, Color32::WHITE),
                ));
            }
        }
    }
    fn gain(&self) -> u8 {
        if self.muted { 0 } else { self.volume }
    }
    fn play(&mut self, path: &std::path::Path, error: &mut String) {
        self.seek = None;
        if self.position >= self.media.duration {
            self.position = 0.;
        }
        self.player = Some(crate::playback::Player::new(
            path,
            &self.media,
            self.position,
            self.gain(),
            error,
        ));
    }
    fn scrub(
        &mut self,
        ui: &Ui,
        response: &Response,
        time: f64,
        path: &std::path::Path,
        error: &mut String,
    ) {
        self.resume |= self.player.take().is_some();
        self.position = time.clamp(0., (self.media.duration - 0.04).max(0.));
        if !response.dragged() && self.resume {
            self.resume = false;
            self.play(path, error);
        } else if self.seek.is_none() || !response.dragged() {
            let size = self.media.preview;
            let path = path.to_owned();
            let time = self.position;
            self.seek = Some(spawn(ui.ctx(), async move {
                crop::frames(&path, time, size, 1).await
            }));
        }
    }
    fn timeline(&mut self, ui: &mut Ui, path: &std::path::Path, error: &mut String) {
        let length = self.media.duration;
        ui.horizontal(|ui| {
            let playing = self.player.is_some();
            ui.spacing_mut().item_spacing.x = 9.;
            ui.spacing_mut().interact_size.y = 18.;
            let play = hit(
                ui,
                vec2(36., 34.),
                if playing { "Pause" } else { "Play" },
                playing,
            );
            let p = ui.painter();
            let center = play.rect.center();
            p.circle_filled(center, if play.hovered() { 17. } else { 16. }, accent(ui));
            if playing {
                for x in [-3.5, 3.5] {
                    p.rect_filled(
                        Rect::from_center_size(center + vec2(x, 0.), vec2(4., 13.)),
                        1,
                        ink(ui),
                    );
                }
            } else {
                p.add(Shape::convex_polygon(
                    vec![
                        center + vec2(-4., -7.),
                        center + vec2(7., 0.),
                        center + vec2(-4., 7.),
                    ],
                    ink(ui),
                    Stroke::NONE,
                ));
            }
            if play
                .on_hover_text(if playing {
                    "Pause (Space)"
                } else {
                    "Play (Space)"
                })
                .clicked()
                || (!ui.ctx().wants_keyboard_input()
                    && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)))
            {
                if playing {
                    self.player = None;
                } else {
                    self.play(path, error);
                }
            }
            let stamp = |t: f64| {
                let ticks = (t * 10.).round() as u64;
                format!("{}:{:02}.{}", ticks / 600, ticks / 10 % 60, ticks % 10)
            };
            ui.label(
                RichText::new(stamp(self.position))
                    .monospace()
                    .color(accent(ui)),
            );
            ui.label(
                RichText::new(format!("/ {}", stamp(length)))
                    .monospace()
                    .color(muted(ui)),
            );
            ui.style_mut().visuals.slider_trailing_fill = true;
            ui.style_mut().visuals.selection.bg_fill = accent(ui);
            ui.spacing_mut().slider_width =
                (ui.available_width() - if self.media.audio { 136. } else { 0. }).max(40.);
            let mut t = self.position;
            let response = ui.add(
                Slider::new(&mut t, 0.0..=length)
                    .show_value(false)
                    .smart_aim(false),
            );
            if response.changed() || response.dragged() || response.drag_stopped() {
                self.scrub(ui, &response, t, path, error);
            }
            if self.media.audio {
                let label = if self.muted {
                    "Unmute preview"
                } else {
                    "Mute preview"
                };
                let speaker = hit(ui, vec2(32., 34.), label, self.muted);
                let center = speaker.rect.center();
                let p = ui.painter();
                let color = if speaker.hovered() {
                    accent(ui)
                } else {
                    ui.visuals().text_color()
                };
                let line = Stroke::new(1.7_f32, color);
                let pt = |x, y| center + vec2(x, y);
                p.add(Shape::closed_line(
                    vec![
                        pt(-10., -3.),
                        pt(-6., -3.),
                        pt(-1., -7.),
                        pt(-1., 7.),
                        pt(-6., 3.),
                        pt(-10., 3.),
                    ],
                    line,
                ));
                if self.muted || self.volume == 0 {
                    for y in [-3., 3.] {
                        p.line_segment([pt(3., y), pt(9., -y)], line);
                    }
                } else {
                    p.add(Shape::line(vec![pt(3., -3.), pt(4., 0.), pt(3., 3.)], line));
                    if self.volume > 50 {
                        p.add(Shape::line(
                            vec![
                                pt(6., -6.),
                                pt(8., -3.),
                                pt(8.5, 0.),
                                pt(8., 3.),
                                pt(6., 6.),
                            ],
                            line,
                        ));
                    }
                }
                if speaker.on_hover_text(label).clicked() {
                    self.muted = !self.muted;
                }
                ui.spacing_mut().slider_width = 82.;
                if ui
                    .add(Slider::new(&mut self.volume, 0..=100).show_value(false))
                    .on_hover_text(format!("Volume {}%", self.volume))
                    .changed()
                {
                    self.muted = false;
                }
            }
        });
        if self.player.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(12));
        }
        const WIDTH: f32 = 68.;
        let duration = self.media.seconds;
        ScrollArea::horizontal()
            .id_salt(path)
            .show_viewport(ui, |ui, visible| {
                let (r, response) = ui.allocate_exact_size(
                    vec2(duration as f32 * WIDTH, 58.),
                    Sense::click_and_drag(),
                );
                let from = (visible.left() / WIDTH) as u32;
                let to = ((visible.right() / WIDTH).ceil() as u32).min(duration);
                // Decode only the visible strip plus a margin for scrolling.
                if from < self.first || to > self.first.saturating_add(32) {
                    self.first = from.saturating_sub(8);
                    self.thumbs.clear();
                    let start = self.first;
                    let path = path.to_owned();
                    self.strip = Some(spawn(ui.ctx(), async move {
                        crop::frames(&path, start, THUMB, 32).await
                    }));
                }
                if (response.clicked() || response.dragged() || response.drag_stopped())
                    && let Some(p) = response.interact_pointer_pos()
                {
                    self.scrub(
                        ui,
                        &response,
                        ((p.x - r.left()) / WIDTH) as f64,
                        path,
                        error,
                    );
                }
                let x = r.left() + self.position as f32 * WIDTH;
                if self.player.is_some() && !visible.x_range().contains(x - r.left()) {
                    ui.scroll_to_rect(
                        Rect::from_center_size(pos2(x, r.center().y), vec2(2., 1.)),
                        Some(Align::Center),
                    );
                }
                for sec in from..to {
                    let cell = Rect::from_min_size(
                        r.min + vec2(sec as f32 * WIDTH, 0.),
                        vec2(WIDTH - 2., 40.),
                    );
                    if let Some(t) = self.thumbs.get((sec - self.first) as usize) {
                        ui.painter().image(t.id(), cell, UNIT, Color32::WHITE);
                    } else {
                        ui.painter()
                            .rect_filled(cell, 2, ui.visuals().extreme_bg_color);
                    }
                    let active = sec == (self.position as u32).min(duration - 1);
                    if active {
                        ui.painter().rect_stroke(
                            cell,
                            2,
                            Stroke::new(2.5_f32, accent(ui)),
                            StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        cell.center_bottom() + vec2(0., 2.),
                        Align2::CENTER_TOP,
                        format!("{}:{:02}", sec / 60, sec % 60),
                        FontId::proportional(12.),
                        if active { accent(ui) } else { muted(ui) },
                    );
                }
                ui.painter()
                    .vline(x, r.y_range(), Stroke::new(2_f32, accent(ui)));
            });
    }
}
impl App {
    pub(super) fn crop_page(&mut self, ui: &mut Ui) {
        let editor = &mut self.cropper;
        editor.update(ui.ctx());
        if !editor.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &editor.error);
        }
        let Some(view) = &mut editor.loaded else {
            if editor.loading.is_some() {
                ui.spinner();
                ui.label("Opening media…");
            } else {
                let (r, res) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 190.), Sense::click());
                let c = if res.hovered() { accent(ui) } else { muted(ui) };
                ui.painter().rect(
                    r,
                    12,
                    ui.visuals().extreme_bg_color,
                    Stroke::new(1_f32, c),
                    StrokeKind::Inside,
                );
                icon(
                    ui.painter(),
                    r.center() - vec2(0., 27.),
                    Icon::Upload,
                    accent(ui),
                    1.3,
                );
                ui.painter().text(
                    r.center() + vec2(0., 13.),
                    Align2::CENTER_CENTER,
                    "Choose an image or video",
                    weight(18.),
                    ui.visuals().text_color(),
                );
                ui.painter().text(
                    r.center() + vec2(0., 40.),
                    Align2::CENTER_CENTER,
                    "or drop a file here",
                    FontId::proportional(14.),
                    c,
                );
                if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.bus.pick(Picker::Crop);
                }
            }
            return;
        };
        let name = editor
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        ui.horizontal(|ui| {
            ui.label(title("Cropper", 24.));
            let filename_width = (ui.available_width() - 196.).max(40.);
            ui.allocate_ui(vec2(filename_width, 32.), |ui| {
                ui.set_min_width(filename_width);
                ui.add(Label::new(RichText::new(name.as_ref()).color(muted(ui))).truncate())
                    .on_hover_text(name.as_ref());
            });
            ui.spacing_mut().item_spacing.x = 8.;
            if ui.button("Change file").clicked() {
                view.player = None;
                self.bus.pick(Picker::Crop);
            }
            if ui.button("Reset").clicked() {
                view.selection = UNIT;
            }
        });
        view.draw(ui);
        let video = view.media.seconds > 0;
        if video {
            view.timeline(ui, &editor.path, &mut editor.error);
        }
        let a = view.area();
        let mut queued = false;
        let target = if video { "mp4" } else { "png" };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - 180.);
                ui.label(title(
                    &format!("{} × {}  ·  {}", a.w, a.h, target.to_uppercase()),
                    16.,
                ));
                ui.colored_label(muted(ui), "Saves a copy beside the original");
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action(ui, vec2(164., 42.), "Save crop", Icon::Crop, true).clicked() {
                    let mut settings = self.s.clone();
                    settings.target = target.into();
                    settings.same = true;
                    settings.limit = false;
                    self.lib.queue.push_back(Job {
                        input: editor.path.display().to_string(),
                        name: format!("{name}  ·  {} × {}", a.w, a.h),
                        settings,
                        convert: true,
                        gallery: None,
                        crop: Some(a),
                        clip: None,
                    });
                    queued = true;
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(12));
                }
            });
        });
        if queued {
            self.save_jobs();
        }
    }
}

#[test]
fn resize_and_move_crop() {
    use eframe::egui::Event as Input;
    let ctx = Context::default();
    let mut view = Canvas {
        media: Media {
            size: [400, 400],
            seconds: 0,
            duration: 0.,
            audio: false,
            preview: [1, 1],
        },
        texture: texture(&ctx, [1, 1], &[255; 4]),
        selection: UNIT,
        drag: None,
        position: 0.,
        player: None,
        volume: 100,
        muted: false,
        resume: false,
        seek: None,
        strip: None,
        first: u32::MAX,
        thumbs: vec![],
    };
    let mut frame = |events: Vec<Input>| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(426., 610.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| view.draw(ui));
            },
        );
        view.area()
    };
    let button = |pos, pressed| {
        vec![
            Input::PointerMoved(pos),
            Input::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    };
    frame(vec![]);
    frame(button(pos2(13., 13.), true));
    assert_eq!(
        frame(vec![Input::PointerMoved(pos2(113., 63.))]),
        Area {
            x: 100,
            y: 50,
            w: 300,
            h: 350
        }
    );
    frame(button(pos2(113., 63.), false));
    frame(button(pos2(213., 213.), true));
    assert_eq!(
        frame(vec![Input::PointerMoved(pos2(50., 50.))]),
        Area {
            x: 0,
            y: 0,
            w: 300,
            h: 350
        }
    );
}

#[tokio::test]
async fn playback_controls() {
    use eframe::egui::Event as Input;
    let ctx = Context::default();
    let mut view = Canvas {
        media: Media {
            size: [320, 240],
            seconds: 10,
            duration: 9.8,
            audio: false,
            preview: [1, 1],
        },
        texture: texture(&ctx, [1, 1], &[255; 4]),
        selection: UNIT,
        drag: None,
        position: 0.,
        player: None,
        volume: 100,
        muted: false,
        resume: false,
        seek: None,
        strip: None,
        first: 0,
        thumbs: vec![],
    };
    // Exercise the UI synchronously before any decoder task gets polled.
    let mut frame = |events: Vec<Input>| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700., 180.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    view.timeline(ui, std::path::Path::new("test.mp4"), &mut String::new())
                });
            },
        );
        (view.player.is_some(), view.position)
    };
    let space = |pressed| {
        vec![Input::Key {
            key: Key::Space,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]
    };
    let click = |pos, pressed| {
        vec![
            Input::PointerMoved(pos),
            Input::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]
    };
    frame(vec![]);
    assert!(frame(space(true)).0);
    frame(space(false));
    frame(click(pos2(80., 55.), true));
    assert!(!frame(vec![Input::PointerMoved(pos2(238., 55.))]).0);
    let (playing, position) = frame(click(pos2(238., 55.), false));
    assert!(playing);
    assert!((position - 3.5).abs() < 0.01);
    assert!(!frame(space(true)).0);
}
