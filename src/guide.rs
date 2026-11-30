use eframe::egui::{self, RichText, TextureHandle, Ui};

const TEXT: &str = include_str!("../doc/user-guide.md");

#[derive(Default)]
pub struct Guide {
    open: bool,
    topic: usize,
    soft_keys: Option<TextureHandle>,
}

impl Guide {
    fn viewport() -> egui::ViewportId {
        egui::ViewportId::from_hash_of("user-guide")
    }

    pub fn open(&mut self, ctx: &egui::Context) {
        if self.open {
            ctx.send_viewport_cmd_to(Self::viewport(), egui::ViewportCommand::Focus);
        }
        self.open = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        if !self.open {
            return false;
        }
        let window = egui::ViewportBuilder::default()
            .with_title("VHF-Sim user guide")
            .with_inner_size([490.0, 620.0])
            .with_min_inner_size([300.0, 240.0]);
        let mut start_call = false;
        ctx.show_viewport_immediate(Self::viewport(), window, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                self.open = false;
                return;
            }
            egui::CentralPanel::default().show(ui, |ui| {
                self.contents(ui, &mut start_call);
            });
        });
        if start_call {
            self.open = false;
        }
        start_call
    }

    fn contents(&mut self, ui: &mut Ui, start_call: &mut bool) {
        let chapters: Vec<_> = TEXT
            .split("\n## ")
            .skip(1)
            .filter_map(|chapter| chapter.split_once('\n'))
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.label("Topic");
            egui::ComboBox::from_id_salt("guide-topic")
                .selected_text(chapters[self.topic].0)
                .show_ui(ui, |ui| {
                    for (i, (heading, _)) in chapters.iter().enumerate() {
                        ui.selectable_value(&mut self.topic, i, *heading);
                    }
                });
            if ui.button("Close guide").clicked() {
                self.open = false;
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(self.topic)
            .show(ui, |ui| {
                let (heading, body) = chapters[self.topic];
                ui.heading(heading);
                if self.topic == 0 && ui.button("Start guided call").clicked() {
                    *start_call = true;
                }
                for paragraph in body.trim().split("\n\n") {
                    if let Some(caption) = paragraph
                        .strip_prefix("![")
                        .and_then(|line| line.strip_suffix("](rd68-soft-keys.png)"))
                    {
                        let texture = self.soft_keys.get_or_insert_with(|| {
                            let decoded = eframe::icon_data::from_png_bytes(include_bytes!(
                                "../doc/rd68-soft-keys.png"
                            ))
                            .expect("bundled soft-key illustration");
                            let image = egui::ColorImage::from_rgba_unmultiplied(
                                [decoded.width as usize, decoded.height as usize],
                                &decoded.rgba,
                            );
                            ui.ctx().load_texture(
                                "Guide soft keys",
                                image,
                                egui::TextureOptions::LINEAR,
                            )
                        });
                        ui.add(
                            egui::Image::new(&*texture)
                                .max_width(ui.available_width().min(280.0))
                                .alt_text(caption),
                        );
                    } else {
                        let mut line = egui::text::LayoutJob::default();
                        for (i, span) in paragraph.split("**").enumerate() {
                            let text = RichText::new(span);
                            let text = if i % 2 == 1 { text.strong() } else { text };
                            text.append_to(
                                &mut line,
                                ui.style(),
                                egui::FontSelection::Default,
                                egui::Align::Center,
                            );
                        }
                        ui.label(line);
                    }
                }
            });
    }
}
