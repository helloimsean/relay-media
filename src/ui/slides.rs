use super::style::*;
use crate::tiktok::{FORMATS, SIZE, Selection};
use eframe::egui::*;
pub(super) struct Picker {
    pub id: String,
    selected: Vec<bool>,
    textures: Vec<Option<TextureHandle>>,
    format: String,
    audio: Option<bool>,
}
impl Picker {
    pub fn new(id: String, count: usize, audio: bool) -> Self {
        Self {
            id,
            selected: vec![true; count],
            textures: vec![None; count],
            format: "jpg".into(),
            audio: audio.then_some(false),
        }
    }
    pub fn count(&self) -> usize {
        self.selected.iter().filter(|s| **s).count()
    }
    pub fn selection(&self) -> Selection {
        Selection {
            id: self.id.clone(),
            slides: self
                .selected
                .iter()
                .enumerate()
                .filter_map(|(n, &on)| on.then_some(n))
                .collect(),
            format: self.format.clone(),
            audio: self.audio == Some(true),
        }
    }
    pub fn thumbnail(&mut self, ctx: &Context, n: usize, data: &[u8]) {
        self.textures[n] = Some(ctx.load_texture(
            "slide",
            ColorImage::from_rgba_unmultiplied(SIZE, data),
            TextureOptions::LINEAR,
        ));
    }
    pub fn draw(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(title(
                &format!("TikTok slides   {}/{}", self.count(), self.selected.len()),
                16.,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    self.selected.fill(false);
                }
                if ui.small_button("Select all").clicked() {
                    self.selected.fill(true);
                }
            });
        });
        ScrollArea::horizontal().id_salt(&self.id).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for (n, selected) in self.selected.iter_mut().enumerate() {
                    let (rect, r) = ui.allocate_exact_size(vec2(94., 112.), Sense::click());
                    let r = r.on_hover_cursor(CursorIcon::PointingHand);
                    if r.clicked() {
                        *selected = !*selected;
                    }
                    r.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::Checkbox,
                            true,
                            *selected,
                            format!("Slide {}", n + 1),
                        )
                    });
                    let p = ui.painter();
                    p.rect_filled(rect, 6, ui.visuals().extreme_bg_color);
                    if let Some(t) = &self.textures[n] {
                        p.image(
                            t.id(),
                            rect.shrink(3.),
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                    }
                    if !*selected {
                        p.rect_filled(rect, 6, Color32::from_black_alpha(100));
                    }
                    let col = if *selected || r.hovered() {
                        accent(ui)
                    } else {
                        muted(ui)
                    };
                    p.rect_stroke(rect, 6, Stroke::new(2_f32, col), StrokeKind::Inside);
                    let badge = rect.left_top() + vec2(17., 17.);
                    p.circle_filled(badge, 12., Color32::from_black_alpha(200));
                    p.text(
                        badge,
                        Align2::CENTER_CENTER,
                        (n + 1).to_string(),
                        weight(13.),
                        Color32::WHITE,
                    );
                    if *selected {
                        let check = rect.right_top() + vec2(-17., 17.);
                        p.circle_filled(check, 11., accent(ui));
                        icon(p, check, Icon::Check, ink(ui), 0.65);
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(title("Save as", 15.));
            for ext in FORMATS {
                ui.selectable_value(&mut self.format, ext.to_string(), ext.to_uppercase());
            }
            if let Some(audio) = &mut self.audio {
                ui.checkbox(audio, "Include MP3");
            }
        });
    }
}

#[test]
fn picking_and_saving_slides() {
    use eframe::egui::Event;
    let ctx = Context::default();
    super::style::fonts(&ctx);
    super::style::apply(&ctx, "Dark", false);
    let mut picker = Picker::new("123".into(), 16, true);
    let mut frame = |events: Vec<Event>| {
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(472., 450.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    picker.draw(ui);
                    assert!(ui.min_rect().width() < 472.);
                });
            },
        );
    };
    frame(vec![]);
    let pos = pos2(150., 100.);
    frame(vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    assert_eq!(picker.count(), 15);
    assert!(!picker.selected[1]);
    picker.format = "png".into();
    picker.audio = Some(true);
    let json = serde_json::to_string(&picker.selection()).unwrap();
    let restored: Selection = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.format, "png");
    assert_eq!(restored.slides[..2], [0, 2]);
    assert!(restored.audio);
}
