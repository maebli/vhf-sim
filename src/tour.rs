use crate::faceplate::PanelMode;
use crate::radio::{Category, Destination};
use crate::station::{CallType, Settings, Station};
use eframe::egui::{self, Color32, Ui};
use std::time::Duration;

pub const GOLD: Color32 = Color32::from_rgb(255, 208, 95);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Soft(usize),
    Enter,
    Cancel,
    Power,
}

impl Station {
    pub fn start_lesson(&mut self) {
        let mut settings = Settings {
            ship: "232123456".into(),
            sounds: false,
            ..Default::default()
        };
        settings
            .directory
            .insert("Beacon".into(), "232123457".into());
        settings
            .directory
            .insert("Harbour".into(), settings.shore.clone());
        let mut radio = Self::new(settings, None, true);
        radio.artwork.clone_from(&self.artwork);
        self.lesson = Some(Box::new(radio));
    }

    fn lesson_complete(&self) -> bool {
        self.log.iter().any(|entry| {
            entry.route == "RX"
                && entry.call.category == Category::Ack
                && entry.call.sender == self.settings.shore
        })
    }

    pub fn lesson_tip(&self) -> (Option<Target>, &'static str) {
        use Target::*;
        if self.lesson_complete() {
            return (
                None,
                "Harbour acknowledged your call and assigned CH 24. The voice conversation would take place on that channel.",
            );
        }
        if !self.powered {
            return (Some(Power), "Turn VOL up to power the practice radio.");
        }
        if let Some((sent, _)) = &self.waiting {
            return if sent.category == Category::Routine
                && matches!(&sent.destination, Destination::Station(id) if id == &self.settings.shore)
            {
                (
                    None,
                    "Wait for Harbour to acknowledge. Watch the channel on the radio display.",
                )
            } else {
                (
                    Some(Soft(3)),
                    "Press Stop to cancel this call. The practice coast station is saved as Harbour.",
                )
            };
        }
        if let Some(form) = &self.compose {
            if form.kind != CallType::Individual
                || matches!(self.panel_mode, PanelMode::Channel | PanelMode::Number)
            {
                return (
                    Some(Cancel),
                    "Press C to leave this draft and start a routine call from the directory.",
                );
            }
            if self.panel_mode == PanelMode::Confirm {
                return if form.target == self.settings.shore {
                    (
                        Some(Enter),
                        "Check the destination on the display. Press E on the keypad to transmit.",
                    )
                } else {
                    (
                        Some(Cancel),
                        "This call is addressed to another station. Press C and select Harbour.",
                    )
                };
            }
            return if form.target == self.settings.shore {
                (
                    Some(Soft(3)),
                    "Harbour is selected. Press the bottom soft key beside Send to review the call.",
                )
            } else {
                (
                    Some(Soft(1)),
                    "Press Dir, the second soft key, until Harbour appears. It is the coast station for this exercise.",
                )
            };
        }
        match self.panel_mode {
            PanelMode::Dsc => (
                Some(Soft(1)),
                "Press the second soft key beside Call to prepare an individual routine call.",
            ),
            _ => (
                Some(Soft(0)),
                "Call Harbour from this practice vessel. Press the top round button beside DSC to open DSC mode.",
            ),
        }
    }

    pub fn lesson_view(&mut self, ui: &mut Ui) -> bool {
        if self.waiting.as_ref().is_some_and(|(sent, time)| {
            time.elapsed() >= Duration::from_secs(2)
                && sent.category == Category::Routine
                && matches!(&sent.destination, Destination::Station(id) if id == &self.settings.shore)
        }) {
            self.acknowledge_shore();
        }
        let (target, tip) = self.lesson_tip();
        let done = self.lesson_complete();
        let mut exit = false;
        egui::Frame::new()
            .fill(Color32::from_rgb(48, 47, 37))
            .inner_margin(8)
            .corner_radius(6)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, "Guided call · practice vessel");
                    exit = ui
                        .small_button(if done { "Finish" } else { "End tutorial" })
                        .clicked();
                });
                ui.label(
                    egui::RichText::new(tip)
                        .size(15.0)
                        .color(Color32::from_rgb(245, 241, 226)),
                );
            });
        egui::ScrollArea::vertical().show(ui, |ui| self.faceplate(ui, target));
        exit
    }
}
