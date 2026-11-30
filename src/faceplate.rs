use crate::radio::{self, Category, NATURES};
use crate::station::{CallType, Station};
use crate::tour::{GOLD, Target};
use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, TextureHandle, Ui, pos2, vec2};
use std::time::{Duration, Instant};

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

#[derive(Clone, Copy, PartialEq, Default)]
pub enum PanelMode {
    #[default]
    Radio,
    Dsc,
    Number,
    Channel,
    Confirm,
    Log(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum SoftKey {
    Ack,
    Ok,
    Silence,
    Dsc,
    Radio,
    Call,
    Directory,
    Log,
    Older,
    Newer,
    Stop,
    Back,
    Erase,
    Send,
    Nature,
    Type,
    Channel,
    Unused,
}

impl SoftKey {
    fn legends(self) -> (&'static str, &'static str) {
        match self {
            Self::Ack => ("Ack", "Acknowledge and tune"),
            Self::Ok => ("OK", "Accept and tune"),
            Self::Silence => ("Stop", "Silence alarm"),
            Self::Dsc => ("DSC", "DSC mode"),
            Self::Radio => ("Rad", "Radio mode"),
            Self::Call => ("Call", "Compose DSC call"),
            Self::Directory => ("Dir", "Next directory entry"),
            Self::Log => ("Log", "Received DSC calls"),
            Self::Older => ("Back", "Older call"),
            Self::Newer => ("Next", "Newer call"),
            Self::Stop => ("Stop", "Cancel pending call"),
            Self::Back => ("Back", "Close distress cover"),
            Self::Erase => ("<", "Erase last digit"),
            Self::Send => ("Send", "Review call before sending"),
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
        if let Some(call) = self.inbox.front() {
            return [
                if call.expects_ack() && call.category == Category::Routine {
                    Ack
                } else {
                    Ok
                },
                Silence,
                Unused,
                Unused,
            ];
        }
        if let Some(form) = &self.compose {
            if form.kind == CallType::Distress {
                return [Back, Nature, Unused, Unused];
            }
            match self.panel_mode {
                PanelMode::Confirm => return [Unused; 4],
                PanelMode::Number => return [Unused, Erase, Unused, Unused],
                PanelMode::Channel => return [Unused, Unused, Unused, Channel],
                _ => {}
            }
            let individual = form.kind == CallType::Individual;
            let directory =
                individual && self.settings.directory.values().any(|id| !radio::group(id));
            let channel =
                form.kind != CallType::Urgency && !(individual && form.target.starts_with("00"));
            return [
                Type,
                if directory { Directory } else { Unused },
                if channel { Channel } else { Unused },
                if individual && !radio::identity(&form.target) {
                    Unused
                } else {
                    Send
                },
            ];
        }
        if self.waiting.is_some() {
            return [Unused, Unused, Unused, Stop];
        }
        match self.panel_mode {
            PanelMode::Dsc => [
                Radio,
                Call,
                if !self.received_log.is_empty() {
                    Log
                } else {
                    Unused
                },
                Unused,
            ],
            PanelMode::Log(i) => [
                Dsc,
                if i + 1 < self.received_log.len() {
                    Older
                } else {
                    Unused
                },
                if i > 0 { Newer } else { Unused },
                Unused,
            ],
            _ => [Dsc, Unused, Unused, Unused],
        }
    }

    pub(crate) fn soft_key(&mut self, row: usize) {
        if let Some(practice) = &mut self.practice {
            practice.last_key = Some(Target::Soft(row));
        }
        match self.soft_keys()[row] {
            SoftKey::Ack | SoftKey::Ok => self.accept(),
            SoftKey::Silence => self.silence(),
            SoftKey::Dsc => self.panel_mode = PanelMode::Dsc,
            SoftKey::Radio => self.panel_mode = PanelMode::Radio,
            SoftKey::Call => self.open_call(CallType::Individual),
            SoftKey::Directory => {
                if let Some(form) = &mut self.compose {
                    let mut entries = self
                        .settings
                        .directory
                        .values()
                        .filter(|id| !radio::group(id));
                    let first = entries.clone().next();
                    entries.find(|id| **id == form.target);
                    if let Some(id) = entries.next().or(first) {
                        form.target.clone_from(id);
                    }
                }
            }
            SoftKey::Log => self.panel_mode = PanelMode::Log(0),
            SoftKey::Older | SoftKey::Newer => {
                if let PanelMode::Log(i) = self.panel_mode {
                    self.panel_mode =
                        PanelMode::Log(if row == 1 { i + 1 } else { i.saturating_sub(1) });
                }
            }
            SoftKey::Stop => {
                self.waiting = None;
                self.panel_mode = PanelMode::Radio;
            }
            SoftKey::Back => self.panel_key('C'),
            SoftKey::Erase => {
                if let Some(form) = &mut self.compose {
                    form.target.pop();
                }
            }
            SoftKey::Send => self.panel_mode = PanelMode::Confirm,
            SoftKey::Nature => {
                if let Some(form) = &mut self.compose {
                    form.nature = (form.nature + 1) % NATURES.len();
                }
            }
            SoftKey::Type => {
                if let Some(form) = &mut self.compose {
                    form.kind = match form.kind {
                        CallType::Individual => CallType::Safety,
                        CallType::Safety => CallType::Urgency,
                        CallType::Urgency if radio::group(&self.settings.group) => CallType::Group,
                        _ => CallType::Individual,
                    };
                    form.channel =
                        if form.kind == CallType::Safety || form.kind == CallType::Urgency {
                            16
                        } else {
                            6
                        };
                    form.target = if form.kind == CallType::Group {
                        self.settings.group.clone()
                    } else {
                        self.settings
                            .directory
                            .values()
                            .find(|id| !radio::group(id))
                            .cloned()
                            .unwrap_or_default()
                    };
                }
            }
            SoftKey::Channel => {
                if self.panel_mode == PanelMode::Channel {
                    if let Some(form) = &mut self.compose {
                        let i = radio::INTERSHIP
                            .iter()
                            .position(|n| *n == form.channel)
                            .unwrap_or(0);
                        form.channel = radio::INTERSHIP[(i + 1) % radio::INTERSHIP.len()];
                        self.digits.clear();
                    }
                } else {
                    self.digits.clear();
                    self.panel_mode = PanelMode::Channel;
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
            let channel;
            let label = if key == SoftKey::Channel && self.panel_mode != PanelMode::Channel {
                channel = format!("Ch{:02}", self.compose.as_ref().unwrap().channel);
                &channel
            } else {
                key.legends().0
            };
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
                if self.panel_mode == PanelMode::Channel {
                    write(1.0, 1.0, "Reply on channel");
                    write(
                        1.0,
                        22.0,
                        &if self.digits.is_empty() {
                            format!("{:02}", form.channel)
                        } else {
                            self.digits.clone()
                        },
                    );
                    return;
                }
                let label = match form.kind {
                    CallType::Individual => "Routine to",
                    CallType::Group => "Group call",
                    CallType::Safety => "Safety",
                    _ => "Urgency",
                };
                write(1.0, 1.0, label);
                let id = &form.target;
                let name = self
                    .settings
                    .directory
                    .iter()
                    .find(|(_, number)| *number == id)
                    .map(|(name, _)| name.as_str());
                let recipient = match form.kind {
                    CallType::Individual if self.panel_mode != PanelMode::Number => {
                        name.unwrap_or(id)
                    }
                    CallType::Individual | CallType::Group => id,
                    _ => "All ships",
                };
                let line: String = recipient
                    .chars()
                    .take(10)
                    .map(|c| if c.is_ascii() { c } else { '?' })
                    .collect();
                write(1.0, 22.0, &line);
                if self.panel_mode == PanelMode::Confirm {
                    write(1.0, 40.0, "Press E to send");
                } else if self.panel_mode == PanelMode::Number {
                    write(1.0, 40.0, "E to enter");
                }
            }
        } else if self.waiting.is_some() {
            write(1.0, 1.0, "Waiting for");
            write(1.0, 17.0, "acknowledge");
        } else if let PanelMode::Log(i) = self.panel_mode {
            if let Some(call) = self.received_log.get(i) {
                write(
                    1.0,
                    1.0,
                    &call.category.label().chars().take(12).collect::<String>(),
                );
                write(1.0, 23.0, &call.sender);
                write(1.0, 40.0, &format!("CH {:02}", call.channel));
            }
        } else if self.panel_mode == PanelMode::Dsc {
            let fix = self.fix();
            if let (Some(lat), Some(lon)) = (fix.latitude, fix.longitude) {
                write(1.0, 1.0, &crate::gps::coordinate(lat, true));
                write(1.0, 17.0, &crate::gps::coordinate(lon, false));
            } else {
                write(1.0, 1.0, "No position");
            }
            write(1.0, 40.0, &format!("{:02} Rx", self.channel));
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
            write(47.0, 45.0, "Rx");
        }
    }

    pub(crate) fn faceplate(&mut self, ui: &mut Ui, hint: Option<Target>) {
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
        let cover = panel.rect(1309.0, 264.0, 411.0, 228.0);
        let cover_open = self
            .compose
            .as_ref()
            .is_some_and(|form| form.kind == CallType::Distress);
        if self.powered && cover_open {
            ui.painter()
                .image(art.open_cover.id(), cover, FULL_IMAGE, Color32::WHITE);
        }
        let target = hint.map(|key| match key {
            Target::Soft(row) => (831.0, [83.0, 244.0, 402.0, 559.0][row], 58.0),
            Target::Enter => (1238.0, 646.0, 58.0),
            Target::Cancel => (966.0, 646.0, 58.0),
            Target::Digit(n) => {
                let i = if n == 0 { 10 } else { usize::from(n - 1) };
                (
                    [966.0, 1103.0, 1238.0][i % 3],
                    [169.0, 328.0, 487.0, 646.0][i / 3],
                    58.0,
                )
            }
            Target::Watch => (604.0, 522.0, 58.0),
            Target::Sixteen => (414.0, 522.0, 58.0),
            Target::Watts => (535.0, 646.0, 58.0),
            Target::Lamp => (724.0, 646.0, 58.0),
            Target::Squelch => (1434.0, 626.0, 102.0),
            Target::Cover => (1514.0, 378.0, 105.0),
            Target::Distress => (1397.0, 380.0, 58.0),
            Target::Power => (1434.0, 129.0, 102.0),
        });
        if let Some((x, y, radius)) = target {
            let center = panel.point(x, y);
            let radius = radius * panel.scale;
            if !ui.clip_rect().contains(center) {
                ui.scroll_to_rect(
                    Rect::from_center_size(center, vec2(radius, radius) * 2.0),
                    None,
                );
            }
            ui.painter().circle_stroke(center, radius, (3.0, GOLD));
        }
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
        if cover_open {
            let button = panel.control(
                ui,
                "distress-send",
                panel.rect(1347.0, 335.0, 98.0, 98.0),
                Sense::drag(),
                "Hold 5 seconds to send distress alert",
            );
            let (focused, pressed, down, released) = ui.input(|i| {
                (
                    i.focused,
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.primary_released(),
                )
            });
            if !focused || !button.contains_pointer() {
                self.hold = None;
            } else if pressed && down && button.is_pointer_button_down_on() {
                self.hold = Some(Instant::now());
            }
            if (down || released)
                && self
                    .hold
                    .is_some_and(|start| start.elapsed() >= Duration::from_secs(5))
            {
                self.hold = None;
                self.send_composed();
            }
            if !down {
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
            if let Some(practice) = &mut self.practice {
                practice.last_key = Some(Target::Cancel);
            }
            self.panel_mode =
                if self.compose.is_some() || matches!(self.panel_mode, PanelMode::Log(_)) {
                    PanelMode::Dsc
                } else {
                    PanelMode::Radio
                };
            self.compose = None;
            self.hold = None;
            self.waiting = None;
            self.digits.clear();
            self.dual = None;
            return;
        }
        if let Some(form) = &mut self.compose {
            if form.kind == CallType::Distress {
                return;
            }
            match (self.panel_mode, key) {
                (PanelMode::Confirm, 'E') => self.send_composed(),
                (PanelMode::Confirm, _) => (),
                (PanelMode::Channel, 'E') => {
                    if self.digits.is_empty()
                        || self
                            .digits
                            .parse::<u16>()
                            .is_ok_and(|n| radio::INTERSHIP.contains(&n))
                    {
                        if let Ok(channel) = self.digits.parse() {
                            form.channel = channel;
                        }
                        self.digits.clear();
                        self.panel_mode = PanelMode::Dsc;
                    }
                }
                (PanelMode::Channel, n) if n.is_ascii_digit() => self.digit(n),
                (PanelMode::Number, 'E')
                    if radio::identity(&form.target) && !radio::group(&form.target) =>
                {
                    self.panel_mode = PanelMode::Dsc
                }
                (_, n) if n.is_ascii_digit() && form.kind == CallType::Individual => {
                    if self.panel_mode != PanelMode::Number {
                        form.target.clear();
                        self.panel_mode = PanelMode::Number;
                    }
                    if form.target.len() < 9 {
                        form.target.push(n);
                    }
                }
                _ => (),
            }
        } else if key == 'E' {
            self.enter();
        } else {
            self.digit(key);
        }
    }
}
