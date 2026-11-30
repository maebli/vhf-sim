use crate::radio::{self, Category, NATURES};
use crate::station::{CallType, Page, Station};
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, TextureHandle, Ui, pos2, vec2};
use std::time::Instant;

const WIDTH: f32 = 2043.0;
const HEIGHT: f32 = 770.0;
const FULL_IMAGE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

#[derive(Clone)]
pub struct Artwork {
    face: TextureHandle,
    open_cover: TextureHandle,
    glyphs: TextureHandle,
}

impl Artwork {
    fn load(ctx: &egui::Context) -> Self {
        let load = |name, bytes: &[u8], options| {
            let decoded = eframe::icon_data::from_png_bytes(bytes).expect("bundled RD68 artwork");
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [decoded.width as usize, decoded.height as usize],
                &decoded.rgba,
            );
            ctx.load_texture(name, image, options)
        };
        Self {
            face: load(
                "RD68 face",
                include_bytes!("../data/simrad-rd68/faceplate.png"),
                egui::TextureOptions::LINEAR,
            ),
            open_cover: load(
                "RD68 open cover",
                include_bytes!("../data/simrad-rd68/distress-open.png"),
                egui::TextureOptions::LINEAR,
            ),
            glyphs: load(
                "RD68 LCD glyphs",
                include_bytes!("../data/simrad-rd68/lcd.png"),
                egui::TextureOptions::NEAREST,
            ),
        }
    }
}

struct Panel {
    origin: Pos2,
    scale: f32,
}

impl Panel {
    fn point(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.point(x, y), vec2(w, h) * self.scale)
    }

    fn control(&self, ui: &mut Ui, id: &str, rect: Rect, sense: Sense, label: &str) -> Response {
        let response = ui.interact(rect, ui.scope_id().with(("RD68", id)), sense);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        if response.is_pointer_button_down_on() || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                rect.height() * 0.4,
                (1.5, Color32::from_white_alpha(155)),
                egui::StrokeKind::Inside,
            );
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(label)
    }

    fn button(&self, ui: &mut Ui, id: &str, x: f32, y: f32, label: &str) -> bool {
        self.control(
            ui,
            id,
            self.rect(x - 53.0, y - 53.0, 106.0, 106.0),
            Sense::click(),
            label,
        )
        .clicked()
    }

    fn knob(&self, ui: &mut Ui, label: &str, center: Pos2, value: f32) -> f32 {
        let rect = Rect::from_center_size(center, vec2(194.0, 194.0) * self.scale);
        let tip = format!(
            "{label} · {:.0}%\nDrag up or down, or click either side to turn",
            value * 100.0
        );
        let response = self.control(ui, label, rect, Sense::click_and_drag(), &tip);
        let step = if response.dragged() {
            -response.drag_delta().y / (220.0 * self.scale)
        } else if response.clicked() {
            if response
                .interact_pointer_pos()
                .is_some_and(|p| p.x < center.x)
            {
                -0.1
            } else {
                0.1
            }
        } else {
            0.0
        };
        let next = (value + step).clamp(0.0, 1.0);
        let angle = (135.0 + next * 270.0).to_radians();
        let marker = center + egui::Vec2::angled(angle) * (63.0 * self.scale);
        ui.painter()
            .circle_filled(marker, 7.0 * self.scale, Color32::from_rgb(218, 214, 192));
        next
    }

    fn lcd_text(&self, ui: &Ui, glyphs: &TextureHandle, x: f32, y: f32, text: &str, large: bool) {
        let cell = if large {
            vec2(23.0, 32.0)
        } else {
            vec2(6.0, 9.0)
        };
        let mut cursor = self.point(155.0 + x * 5.12, 81.0 + y * 5.15);
        for byte in text.bytes().filter(|c| (32..127).contains(c)) {
            let source = if large {
                if !byte.is_ascii_digit() {
                    continue;
                }
                pos2(f32::from(byte - b'0') * 23.0, 54.0)
            } else {
                let i = byte - b' ';
                pos2(f32::from(i % 16) * 6.0, f32::from(i / 16) * 9.0)
            };
            let uv = Rect::from_min_max(
                pos2(source.x / 230.0, source.y / 86.0),
                pos2((source.x + cell.x) / 230.0, (source.y + cell.y) / 86.0),
            );
            let size = cell * vec2(5.12, 5.15) * self.scale;
            ui.painter().image(
                glyphs.id(),
                Rect::from_min_size(cursor, size),
                uv,
                Color32::from_rgb(16, 29, 16),
            );
            cursor.x += size.x;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SoftKey {
    Accept,
    Silence,
    Dsc,
    Gps,
    Directory,
    Log,
    Stop,
    Back,
    Send,
    Nature,
    Type,
    Channel,
    Unused,
}

impl SoftKey {
    fn legends(self) -> (&'static str, &'static str) {
        match self {
            Self::Accept => ("OK", "Accept & tune"),
            Self::Silence => ("Mute", "Silence alarm"),
            Self::Dsc => ("DSC", "DSC call"),
            Self::Gps => ("GPS", "GPS position"),
            Self::Directory => ("Dir", "Station directory"),
            Self::Log => ("Log", "Call log"),
            Self::Stop => ("Stop", "Cancel pending call"),
            Self::Back => ("Back", "Close call"),
            Self::Send => ("Send", "Transmit call"),
            Self::Nature => ("Nature", "Select distress designation"),
            Self::Type => ("Type", "Select call type"),
            Self::Channel => ("Chan", "Select working channel"),
            Self::Unused => ("", ""),
        }
    }
}

impl Station {
    fn soft_keys(&self) -> [SoftKey; 4] {
        use SoftKey::*;
        if !self.inbox.is_empty() {
            [Accept, Silence, Unused, Unused]
        } else if let Some(form) = &self.compose {
            if form.kind == CallType::Distress {
                [Back, Nature, Unused, Unused]
            } else {
                [
                    Send,
                    Type,
                    if form.kind == CallType::Urgency {
                        Unused
                    } else {
                        Channel
                    },
                    Back,
                ]
            }
        } else if self.waiting.is_some() {
            [Stop, Unused, Unused, Log]
        } else {
            [Dsc, Gps, Directory, Log]
        }
    }

    pub(crate) fn soft_key(&mut self, row: usize) {
        match self.soft_keys()[row] {
            SoftKey::Accept => self.accept(),
            SoftKey::Silence => self.silence(),
            SoftKey::Dsc => self.open_call(CallType::Individual),
            SoftKey::Gps => self.page = Page::Position,
            SoftKey::Directory => self.page = Page::Directory,
            SoftKey::Log => self.page = Page::Log,
            SoftKey::Stop => self.waiting = None,
            SoftKey::Back => {
                self.compose = None;
                self.hold = None;
            }
            SoftKey::Send => self.send_composed(),
            SoftKey::Nature => {
                if let Some(form) = &mut self.compose {
                    form.nature = (form.nature + 1) % NATURES.len();
                }
            }
            SoftKey::Type => {
                if let Some(form) = &mut self.compose {
                    form.kind = match form.kind {
                        CallType::Individual => CallType::Group,
                        CallType::Group => CallType::Safety,
                        CallType::Safety => CallType::Urgency,
                        _ => CallType::Individual,
                    };
                }
            }
            SoftKey::Channel => {
                if let Some(form) = &mut self.compose
                    && form.kind != CallType::Urgency
                {
                    let i = radio::INTERSHIP
                        .iter()
                        .position(|n| *n == form.channel)
                        .unwrap_or(0);
                    form.channel = radio::INTERSHIP[(i + 1) % radio::INTERSHIP.len()];
                }
            }
            SoftKey::Unused => (),
        }
    }

    fn screen(&self, ui: &Ui, panel: &Panel, glyphs: &TextureHandle) {
        if !self.powered {
            return;
        }
        let level = f32::from(self.settings.backlight.min(5)) / 5.0;
        let glass = if self.settings.contrast {
            Color32::from_rgb(196, 221, 159)
        } else {
            Color32::from_rgb(
                (54.0 + 78.0 * level) as u8,
                (91.0 + 76.0 * level) as u8,
                (69.0 + 43.0 * level) as u8,
            )
        };
        ui.painter().rect_filled(
            panel.rect(154.0, 81.0, 516.0, 283.0),
            2.0 * panel.scale,
            glass,
        );
        let write = |x, y, text: &str| panel.lcd_text(ui, glyphs, x, y, text, false);
        for (i, key) in self.soft_keys().into_iter().enumerate() {
            let label = key.legends().0;
            write(
                99.0 - label.len() as f32 * 6.0,
                12.0 + i as f32 * 11.0,
                label,
            );
        }
        if let Some(call) = self.inbox.front() {
            write(1.0, 1.0, "Incoming");
            write(
                1.0,
                13.0,
                call.category
                    .label()
                    .get(..12)
                    .unwrap_or(call.category.label()),
            );
            write(1.0, 26.0, &call.sender);
            write(1.0, 40.0, &format!("CH {:02}", call.channel));
        } else if let Some(form) = &self.compose {
            if form.kind == CallType::Distress {
                write(1.0, 1.0, "Distress");
                let nature = NATURES[form.nature];
                write(1.0, 23.0, nature.get(..10).unwrap_or(nature));
                let seconds = self
                    .hold
                    .map_or(5, |t| 5u64.saturating_sub(t.elapsed().as_secs()));
                write(1.0, 40.0, &format!("Hold {seconds}s"));
            } else {
                let label = match form.kind {
                    CallType::Individual => "Individual",
                    CallType::Group => "Group",
                    CallType::Safety => "Safety",
                    _ => "Urgency",
                };
                write(1.0, 1.0, label);
                write(
                    1.0,
                    22.0,
                    if matches!(form.kind, CallType::Safety | CallType::Urgency) {
                        "All ships"
                    } else {
                        &form.target
                    },
                );
                write(
                    1.0,
                    40.0,
                    &format!(
                        "CH {:02}",
                        if form.kind == CallType::Urgency {
                            16
                        } else {
                            form.channel
                        }
                    ),
                );
            }
        } else {
            let watch16 = self
                .dual
                .is_some_and(|t| t.elapsed().as_millis() % 1150 < 150);
            let channel = if watch16 { 16 } else { self.channel };
            let digits = if self.digits.is_empty() {
                format!("{channel:02}")
            } else {
                self.digits.clone()
            };
            panel.lcd_text(ui, glyphs, 1.0, 21.0, &digits, true);
            write(47.0, 12.0, "INT");
            write(
                47.0,
                23.0,
                if watch16 || self.watts == 25 {
                    "Hi"
                } else {
                    "Lo"
                },
            );
            if self.dual.is_some() {
                write(47.0, 34.0, "D/W");
            }
            write(
                47.0,
                45.0,
                if self.waiting.is_some() { "ACK?" } else { "Rx" },
            );
        }
    }

    pub(crate) fn faceplate(&mut self, ui: &mut Ui) {
        let art = self
            .artwork
            .get_or_insert_with(|| Artwork::load(ui.ctx()))
            .clone();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, width * HEIGHT / WIDTH), Sense::hover());
        let panel = Panel {
            origin: rect.min,
            scale: width / WIDTH,
        };
        ui.painter()
            .image(art.face.id(), rect, FULL_IMAGE, Color32::WHITE);
        self.screen(ui, &panel, &art.glyphs);
        let old_volume = if self.powered {
            self.settings.volume
        } else {
            0.0
        };
        let volume = panel.knob(ui, "Volume / power", panel.point(1434.0, 129.0), old_volume);
        if volume != old_volume {
            self.settings.volume = volume;
            if self.powered != (volume > 0.001) {
                self.power();
            }
        }
        self.settings.squelch = panel.knob(
            ui,
            "Squelch",
            panel.point(1434.0, 626.0),
            self.settings.squelch,
        );
        if !self.powered {
            return;
        }
        let keys = self.soft_keys();
        for (i, y) in [83.0, 244.0, 402.0, 559.0].into_iter().enumerate() {
            if keys[i] != SoftKey::Unused
                && panel.button(ui, &format!("soft-{i}"), 831.0, y, keys[i].legends().1)
            {
                self.soft_key(i);
            }
        }
        for (row, keys) in ["123", "456", "789", "C0E"].iter().enumerate() {
            for (col, key) in keys.chars().enumerate() {
                let text = key.to_string();
                if panel.button(
                    ui,
                    &text,
                    [966.0, 1103.0, 1238.0][col],
                    [169.0, 328.0, 487.0, 646.0][row],
                    &text,
                ) {
                    self.panel_key(key);
                }
            }
        }
        if panel.button(ui, "16", 414.0, 522.0, "Channel 16") {
            self.key();
            self.tune(16);
        }
        if panel.button(ui, "dw", 604.0, 522.0, "Dual watch") && self.channel != 16 {
            self.key();
            self.dual = if self.dual.is_some() {
                None
            } else {
                Some(Instant::now())
            };
        }
        if panel.button(ui, "watts", 535.0, 646.0, "Transmit power · 1 / 25 W")
            && !radio::low_power(self.channel)
        {
            self.key();
            self.watts = if self.watts == 25 { 1 } else { 25 };
        }
        if panel.button(ui, "lamp", 724.0, 646.0, "Display backlight") {
            self.key();
            self.settings.backlight = (self.settings.backlight + 1) % 6;
        }
        let cover = panel.rect(1309.0, 264.0, 411.0, 228.0);
        if self
            .compose
            .as_ref()
            .is_some_and(|form| form.kind == CallType::Distress)
        {
            ui.painter()
                .image(art.open_cover.id(), cover, FULL_IMAGE, Color32::WHITE);
            let button = panel.control(
                ui,
                "distress-send",
                panel.rect(1347.0, 335.0, 98.0, 98.0),
                Sense::click(),
                "Hold 5 seconds to send distress alert",
            );
            if button.is_pointer_button_down_on() && button.hovered() && ui.input(|i| i.focused) {
                let start = self.hold.get_or_insert_with(Instant::now);
                if start.elapsed().as_secs() >= 5 {
                    self.hold = None;
                    self.send_composed();
                }
            } else {
                self.hold = None;
            }
            if panel
                .control(
                    ui,
                    "close-cover",
                    panel.rect(1492.0, 273.0, 217.0, 209.0),
                    Sense::click(),
                    "Close distress cover",
                )
                .clicked()
            {
                self.compose = None;
                self.hold = None;
            }
        } else if self
            .waiting
            .as_ref()
            .is_none_or(|(call, _)| call.category != Category::Distress)
            && panel
                .control(
                    ui,
                    "open-cover",
                    cover,
                    Sense::click(),
                    "Open distress cover",
                )
                .clicked()
        {
            self.open_call(CallType::Distress);
        }
    }

    pub(crate) fn panel_key(&mut self, key: char) {
        if key == 'C' {
            self.compose = None;
            self.hold = None;
            self.digits.clear();
            self.dual = None;
            return;
        }
        if let Some(form) = &mut self.compose {
            if key == 'E' && form.kind != CallType::Distress {
                self.send_composed();
            } else if key.is_ascii_digit()
                && matches!(form.kind, CallType::Individual | CallType::Group)
            {
                if form.target.len() >= 9 {
                    form.target.clear();
                }
                form.target.push(key);
            }
        } else if key == 'E' {
            self.enter();
        } else {
            self.digit(key);
        }
    }
}
