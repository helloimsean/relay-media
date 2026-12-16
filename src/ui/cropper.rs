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
    second: u32,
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
                        second: 0,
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
            - if self.media.seconds > 0 { 365. } else { 288. })
        .clamp(190., 550.);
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
    fn timeline(&mut self, ui: &mut Ui, path: &std::path::Path) {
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
                if (response.clicked() || response.dragged())
                    && let Some(p) = response.interact_pointer_pos()
                {
                    let sec = (((p.x - r.left()) / WIDTH) as u32).min(duration - 1);
                    if sec != self.second {
                        self.second = sec;
                        let size = self.media.preview;
                        let path = path.to_owned();
                        self.seek = Some(spawn(ui.ctx(), async move {
                            crop::frames(&path, sec, size, 1).await
                        }));
                    }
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
                    let active = sec == self.second;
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
            if ui.button("Change file").clicked() {
                self.bus.pick(Picker::Crop);
            }
            if ui.button("Reset").clicked() {
                view.selection = UNIT;
            }
            ui.add(Label::new(name.as_ref()).truncate());
        });
        view.draw(ui);
        let video = view.media.seconds > 0;
        if video {
            view.timeline(ui, &editor.path);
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
                    ui.ctx().request_repaint();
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
            preview: [1, 1],
        },
        texture: texture(&ctx, [1, 1], &[255; 4]),
        selection: UNIT,
        drag: None,
        second: 0,
        seek: None,
        strip: None,
        first: u32::MAX,
        thumbs: vec![],
    };
    let mut frame = |events: Vec<Input>| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(426., 714.))),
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
