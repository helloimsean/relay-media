use eframe::egui::*;
pub type C = Color32;
pub fn rgb(n: u32) -> C {
    C::from_rgb((n >> 16) as _, (n >> 8) as _, n as _)
}
pub fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    let mut bold = f.families[&FontFamily::Proportional].clone();
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("WINDIR") {
        let dir = std::path::PathBuf::from(dir).join("Fonts");
        for (family, file) in [
            (
                f.families.get_mut(&FontFamily::Proportional).unwrap(),
                "segoeui.ttf",
            ),
            (&mut bold, "seguisb.ttf"),
        ] {
            if let Ok(data) = std::fs::read(dir.join(file)) {
                f.font_data
                    .insert(file.into(), FontData::from_owned(data).into());
                family.insert(0, file.into());
            }
        }
    }
    #[cfg(not(windows))]
    bold.shrink_to_fit();
    f.families.insert(FontFamily::Name("medium".into()), bold);
    ctx.set_fonts(f);
}
pub fn weight(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn title(s: &str, size: f32) -> RichText {
    RichText::new(s).font(weight(size))
}
pub fn palette(name: &str) -> [C; 6] {
    match name {
        "Ember" => [0x0f1117, 0x13161e, 0x191d27, 0x2b3344, 0xff7615, 0x9baec6],
        "Light" => [0xf9fafc, 0xeff2f6, 0xffffff, 0xd1d8e1, 0x086b61, 0x536174],
        "Dark" => [0x141415, 0x1c1c1e, 0x222225, 0x39393e, 0x8cbcff, 0xb0b0ba],
        "Mocha" => [0x1e1e2e, 0x181825, 0x2c2c41, 0x484860, 0xcba6f7, 0xbac0dc],
        _ => [0x10141b, 0x161b24, 0x1b222d, 0x303946, 0x62e5c0, 0xa1adbf],
    }
    .map(rgb)
}
pub fn apply(ctx: &Context, name: &str, compact: bool) -> C {
    let [bg, panel, field, line, a, muted] = palette(name);
    let mut v = if name == "Light" {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    let text = if v.dark_mode {
        rgb(0xf1f4fa)
    } else {
        rgb(0x192231)
    };
    v.error_fg_color = if v.dark_mode {
        rgb(0xff7979)
    } else {
        rgb(0xa82028)
    };
    v.panel_fill = bg;
    v.window_fill = panel;
    v.extreme_bg_color = field;
    v.faint_bg_color = muted;
    v.window_stroke = Stroke::new(1_f32, line);
    v.widgets.noninteractive.bg_stroke = v.window_stroke;
    v.widgets.noninteractive.fg_stroke.color = text;
    v.selection.bg_fill = field.lerp_to_gamma(a, 0.23);
    v.selection.stroke.color = a;
    v.hyperlink_color = a;
    for (w, mix) in [
        (&mut v.widgets.inactive, 0.),
        (&mut v.widgets.hovered, 0.065),
        (&mut v.widgets.active, 0.14),
        (&mut v.widgets.open, 0.1),
    ] {
        w.bg_fill = field.lerp_to_gamma(a, mix);
        w.weak_bg_fill = w.bg_fill;
        w.fg_stroke.color = text;
        w.bg_stroke = Stroke::new(1_f32, if mix > 0. { a } else { line });
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.;
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| {
        let s = &mut st.spacing;
        s.item_spacing = vec2(14., 7.);
        s.interact_size.y = if compact { 34. } else { 42. };
        s.button_padding = vec2(13., 5.);
        s.icon_width = 14.;
        st.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        st.text_styles.insert(TextStyle::Button, weight(15.));
    });
    a
}
pub fn muted(ui: &Ui) -> C {
    ui.visuals().faint_bg_color
}
pub fn accent(ui: &Ui) -> C {
    ui.visuals().hyperlink_color
}
pub fn ink(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        rgb(0x102122)
    } else {
        C::WHITE
    }
}
pub fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter()
        .rect_filled(r, 0, ui.visuals().window_stroke.color);
}
#[derive(Clone, Copy)]
pub enum Icon {
    Download,
    Convert,
    Crop,
    Queue,
    History,
    Gear,
    Folder,
    Link,
    Upload,
    Video,
    Audio,
    Clipboard,
    Check,
}
pub fn icon(p: &Painter, center: Pos2, i: Icon, c: C, k: f32) {
    let pt = |x: f32, y: f32| center + vec2(x - 12., y - 12.) * k;
    let s = Stroke::new(1.8 * k, c);
    let path = |pts: &[(i32, i32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| pt(x as _, y as _)).collect(),
            s,
        ));
    };
    match i {
        Icon::Download | Icon::Upload => {
            path(&[(3, 15), (3, 20), (21, 20), (21, 15)]);
            path(&[(12, 3), (12, 15)]);
            if matches!(i, Icon::Upload) {
                path(&[(6, 9), (12, 3), (18, 9)])
            } else {
                path(&[(6, 9), (12, 15), (18, 9)])
            }
        }
        Icon::Crop => {
            path(&[(6, 2), (6, 18), (22, 18)]);
            path(&[(2, 6), (18, 6), (18, 22)]);
        }
        Icon::Convert => {
            path(&[(3, 7), (20, 7), (16, 3)]);
            path(&[(21, 17), (4, 17), (8, 21)])
        }
        Icon::Queue => {
            for y in [6, 12, 18] {
                path(&[(8, y), (21, y)]);
                p.circle_filled(pt(3., y as f32), 1.2 * k, c);
            }
        }
        Icon::History => {
            p.circle_stroke(center, 9. * k, s);
            path(&[(12, 6), (12, 12), (16, 15)]);
        }
        Icon::Gear => {
            p.circle_stroke(center, 3. * k, s);
            let points = (0..=32)
                .map(|j| {
                    center
                        + Vec2::angled(std::f32::consts::TAU * (j as f32 + 0.5) / 32.)
                            * (if j % 4 == 1 || j % 4 == 2 { 10. } else { 8. })
                            * k
                })
                .collect();
            p.add(Shape::line(points, s));
        }
        Icon::Folder => path(&[(2, 5), (9, 5), (11, 7), (22, 7), (22, 19), (2, 19), (2, 5)]),
        Icon::Link => {
            path(&[(9, 15), (15, 9)]);
            path(&[
                (6, 10),
                (3, 13),
                (2, 16),
                (3, 19),
                (5, 21),
                (8, 22),
                (11, 21),
                (14, 18),
            ]);
            path(&[
                (10, 6),
                (13, 3),
                (16, 2),
                (19, 3),
                (21, 5),
                (22, 8),
                (21, 11),
                (18, 14),
            ])
        }
        Icon::Video => {
            p.rect_stroke(
                Rect::from_min_max(pt(2., 6.), pt(15., 18.)),
                2,
                s,
                StrokeKind::Middle,
            );
            path(&[(15, 10), (22, 6), (22, 18), (15, 14)])
        }
        Icon::Audio => {
            path(&[(9, 17), (9, 6), (20, 3), (20, 14)]);
            for (x, y) in [(6., 17.), (17., 14.)] {
                p.circle_stroke(pt(x, y), 3. * k, s);
            }
        }
        Icon::Clipboard => {
            path(&[(8, 5), (4, 5), (4, 21), (20, 21), (20, 5), (16, 5)]);
            p.rect_stroke(
                Rect::from_min_max(pt(8., 3.), pt(16., 7.)),
                1,
                s,
                StrokeKind::Middle,
            );
        }
        Icon::Check => path(&[(4, 12), (10, 18), (20, 6)]),
    }
}
pub fn hit(ui: &mut Ui, size: Vec2, text: &str, selected: bool) -> Response {
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    res.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, ui.is_enabled(), selected, text)
    });
    if res.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.),
            9,
            Stroke::new(1_f32, accent(ui)),
            StrokeKind::Outside,
        );
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn action(ui: &mut Ui, size: Vec2, text: &str, i: Icon, primary: bool) -> Response {
    let res = hit(ui, size, text, false);
    let r = res.rect;
    let c = if primary {
        ink(ui)
    } else {
        ui.visuals().text_color()
    };
    let bg = if primary {
        accent(ui)
    } else {
        ui.visuals().extreme_bg_color
    };
    ui.painter().rect_filled(
        r,
        8,
        if res.hovered() {
            bg.lerp_to_gamma(c, 0.1)
        } else {
            bg
        },
    );
    let g = ui.painter().layout_no_wrap(text.into(), weight(15.), c);
    let start = r.center() - vec2((g.size().x + 26.) / 2., 0.);
    icon(ui.painter(), start + vec2(9., 0.), i, c, 0.82);
    ui.painter()
        .galley(start + vec2(26., -g.size().y / 2.), g, c);
    res
}
pub fn choice(ui: &mut Ui, label: &str, current: &mut String, options: &[&str]) {
    ui.label(title(label, 15.));
    let display = |v: &str| match label {
        "Format" | "Convert to" => v.to_uppercase(),
        "Audio bitrate" => format!("{v} kbps"),
        _ => v.to_owned(),
    };
    ComboBox::from_id_salt(label)
        .width(ui.available_width())
        .selected_text(display(current))
        .show_ui(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for &item in options {
                ui.selectable_value(current, item.to_owned(), display(item));
            }
        });
}
pub fn toggle(ui: &mut Ui, text: &str, val: &mut bool) -> bool {
    switch(ui, text, val, false)
}
pub fn switch(ui: &mut Ui, text: &str, val: &mut bool, traffic: bool) -> bool {
    let res = hit(
        ui,
        vec2(ui.available_width(), ui.spacing().interact_size.y - 8.),
        text,
        *val,
    );
    if res.clicked() {
        *val = !*val
    }
    let r = res.rect;
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(15.),
        ui.visuals().text_color(),
    );
    let mid = r.right_center() - vec2(20., 0.);
    let t = if ui.style().animation_time > 0. {
        ui.ctx()
            .animate_bool_with_time(res.id.with(text), *val, ui.style().animation_time)
    } else {
        u8::from(*val) as f32
    };
    let bg = if traffic {
        Color32::from_rgb(211, 56, 71).lerp_to_gamma(Color32::from_rgb(21, 166, 92), t)
    } else if *val {
        accent(ui)
    } else if res.hovered() {
        muted(ui)
    } else {
        ui.visuals()
            .window_stroke
            .color
            .lerp_to_gamma(muted(ui), 0.25)
    };
    ui.painter()
        .rect_filled(Rect::from_center_size(mid, vec2(40., 22.)), 11, bg);
    ui.painter().circle_filled(
        mid + vec2(18. * t - 9., 0.),
        8.,
        if *val { ink(ui) } else { C::WHITE },
    );
    res.clicked()
}

pub fn success(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        rgb(0x19d6a4)
    } else {
        rgb(0x006852)
    }
}
