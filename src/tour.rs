mod scenarios;

use crate::audio::Audio;
use crate::faceplate::PanelMode;
use crate::network::Connection;
use crate::radio::{Call, Category, Destination};
use crate::station::{CallType, Composer, Page, Settings, Station};
use eframe::egui::{self, Color32, Ui};
use scenarios::{CATALOG, Scenario};
use std::time::Duration;

pub const GOLD: Color32 = Color32::from_rgb(255, 208, 95);
use crate::station::{PRACTICE_BEACON as BEACON, PRACTICE_FLEET as FLEET, PRACTICE_SHIP as SHIP};
const RMC: &str = "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Soft(usize),
    Enter,
    Cancel,
    Power,
    Digit(u8),
    Watch,
    Sixteen,
    Watts,
    Lamp,
    Squelch,
    Cover,
    Distress,
}

type Tip = (Option<Target>, &'static str);

fn hint(target: Target, text: &'static str) -> Tip {
    (Some(target), text)
}

#[derive(Clone, Copy, PartialEq)]
enum Transmission {
    Harbour,
    Beacon,
    Keypad,
    Group,
    Safety,
    Urgency,
    Distress,
}

impl Transmission {
    fn kind(self) -> CallType {
        match self {
            Self::Harbour | Self::Beacon | Self::Keypad => CallType::Individual,
            Self::Group => CallType::Group,
            Self::Safety => CallType::Safety,
            Self::Urgency => CallType::Urgency,
            Self::Distress => CallType::Distress,
        }
    }

    fn address(self, s: &Station) -> &str {
        match self {
            Self::Harbour => &s.settings.shore,
            Self::Beacon | Self::Keypad => BEACON,
            Self::Group => FLEET,
            _ => "All stations",
        }
    }

    fn correct(self, call: &Call, s: &Station) -> bool {
        let category = match self {
            Self::Harbour | Self::Beacon | Self::Keypad | Self::Group => Category::Routine,
            Self::Safety => Category::Safety,
            Self::Urgency => Category::Urgency,
            Self::Distress => Category::Distress,
        };
        call.category == category
            && call.destination.label() == self.address(s)
            && match self {
                Self::Harbour => true,
                Self::Distress => call.nature == 3 && call.channel == 16,
                Self::Urgency => call.channel == 16,
                _ => call.channel == 72,
            }
    }

    fn tip(self, s: &Station) -> Tip {
        use Target::*;
        if !s.powered {
            return hint(Power, "Turn VOL up to power the practice radio.");
        }
        if !s.inbox.is_empty() {
            return hint(Soft(0), "Accept the incoming call first.");
        }
        if s.waiting.is_some() {
            return hint(
                Soft(3),
                "Press Stop to clear the pending call and try again.",
            );
        }
        let Some(form) = &s.compose else {
            return match (self, s.panel_mode) {
                (Self::Distress, _) => hint(
                    Cover,
                    "Open the black DISTRESS cover on the practice radio.",
                ),
                (_, PanelMode::Dsc) => hint(Soft(1), "Press Call to open a routine call draft."),
                _ => hint(
                    Soft(0),
                    "Press the top soft key beside DSC to open DSC mode.",
                ),
            };
        };
        if form.kind == CallType::Distress && self == Self::Distress {
            return if form.nature == 3 {
                hint(
                    Distress,
                    "Hold the red DIST button for five seconds to transmit the simulated alert.",
                )
            } else {
                hint(Soft(1), "Press Nature until Person overboard appears.")
            };
        }
        if form.kind == CallType::Distress || self == Self::Distress {
            return hint(Cancel, "Press C to leave this draft.");
        }
        let desired = self.address(s);
        let address_ok =
            !matches!(form.kind, CallType::Individual | CallType::Group) || form.target == desired;
        let channel_ok = matches!(self, Self::Harbour | Self::Urgency) || form.channel == 72;
        match s.panel_mode {
            PanelMode::Confirm if form.kind == self.kind() && address_ok && channel_ok => {
                hint(Enter, "Check the call on the display. Press E to transmit.")
            }
            PanelMode::Confirm => hint(
                Cancel,
                "The draft does not match the exercise. Press C and prepare a new call.",
            ),
            PanelMode::Number if self == Self::Keypad => {
                if form.target == BEACON {
                    hint(Enter, "Press E to accept the nine-digit vessel MMSI.")
                } else if let Some(rest) = BEACON.strip_prefix(&form.target) {
                    hint(
                        Target::Digit(rest.as_bytes()[0] - b'0'),
                        "Enter Beacon’s MMSI, 232123457, one digit at a time.",
                    )
                } else {
                    hint(Soft(1), "Press < to erase the incorrect digits.")
                }
            }
            PanelMode::Number => hint(Cancel, "Press C to leave number entry and reopen the call."),
            PanelMode::Channel => channel_tip(&s.digits, 72),
            _ if form.kind != self.kind() => hint(
                Soft(0),
                match self {
                    Self::Group => "Press Type until Group call appears.",
                    Self::Safety => "Press Type until Safety appears.",
                    Self::Urgency => "Press Type until Urgency appears.",
                    _ => "Press Type until Routine to appears.",
                },
            ),
            _ if !address_ok => match self {
                Self::Keypad => hint(
                    Digit(2),
                    "Use the keypad to enter Beacon’s MMSI, 232123457. Start with 2.",
                ),
                Self::Harbour => hint(
                    Soft(1),
                    "Press Dir until Harbour appears. Harbour will assign the working channel.",
                ),
                _ => hint(Soft(1), "Press Dir until Beacon appears."),
            },
            _ if !channel_ok => hint(
                Soft(2),
                "Press the channel soft key to choose working channel 72.",
            ),
            _ => hint(
                Soft(3),
                "Press Send to review the call before transmission.",
            ),
        }
    }
}

fn channel_tip(digits: &str, channel: u16) -> Tip {
    let first = (channel / 10) as u8;
    let second = (channel % 10) as u8;
    let instruction = match channel {
        17 => "Enter 1 then 7 for channel 17.",
        24 => "Enter 2 then 4 to return to Harbour on channel 24.",
        70 => "Try channel 70. Enter 7 then 0.",
        _ => "Enter 7 then 2 for channel 72.",
    };
    if digits.parse::<u16>() == Ok(channel) {
        hint(Target::Enter, "Press E to confirm the channel.")
    } else if digits.len() == 1 && digits.as_bytes()[0] == b'0' + first {
        hint(Target::Digit(second), instruction)
    } else if digits.len() == 1 {
        hint(
            Target::Digit(first),
            "Finish the incorrect two-digit entry, then enter the requested channel again.",
        )
    } else {
        hint(Target::Digit(first), instruction)
    }
}

#[derive(Clone, Copy)]
enum Step {
    RejectChannel70,
    CallHarbourByVoice,
    Send(Transmission),
    Reply,
    Clock,
    Channel(u16),
    Read(Page, &'static str),
    Check {
        page: Page,
        target: Option<Target>,
        text: &'static str,
        met: fn(&Station) -> bool,
    },
}

impl Step {
    fn page(self) -> Page {
        match self {
            Self::Read(page, _) | Self::Check { page, .. } => page,
            _ => Page::Radio,
        }
    }

    fn reached(self, s: &Station) -> bool {
        match self {
            Self::Send(goal) => s
                .log
                .iter()
                .find(|entry| entry.route == "TX")
                .is_some_and(|entry| goal.correct(&entry.call, s)),
            Self::Reply => {
                s.waiting.is_none()
                    && s.log.front().is_some_and(|entry| {
                        entry.route == "RX"
                            && entry.call.category == Category::Ack
                            && entry.call.channel == s.channel
                    })
            }
            Self::CallHarbourByVoice => {
                !s.settings.speech.can_call_station() || s.speech.finished_call_on(24)
            }
            Self::RejectChannel70 => {
                s.channel == 16
                    && s.practice
                        .as_ref()
                        .is_some_and(|p| p.entered_channel == Some(70))
            }
            Self::Channel(n) => s.powered && s.channel == n && s.digits.is_empty(),
            Self::Check { met, .. } => met(s),
            Self::Read(..) | Self::Clock => false,
        }
    }

    fn tip(self, s: &Station) -> Tip {
        match self {
            Self::Send(goal) => goal.tip(s),
            Self::CallHarbourByVoice if s.channel != 24 => channel_tip(&s.digits, 24),
            Self::CallHarbourByVoice if s.settings.speech.stt_model().is_empty() => (
                None,
                "Harbour acknowledged on channel 24. Type your vessel name and a radio check, then press Call station.",
            ),
            Self::CallHarbourByVoice => (
                None,
                "Press Record call and say “Harbour Radio, this is Silver Moon. Radio check, over.” Use your own vessel name if you like. Press Send call for Harbour’s reply.",
            ),
            Self::Reply => (
                None,
                "Wait for the other station to acknowledge. Watch the working channel on the display.",
            ),
            Self::Clock => (
                None,
                "Five minutes normally elapse before a repeat. Advance the exercise clock and check the transmit log.",
            ),
            Self::Read(_, text) => (None, text),
            Self::RejectChannel70 => channel_tip(&s.digits, 70),
            Self::Channel(n) => channel_tip(&s.digits, n),
            Self::Check { target, text, .. } => (target, text),
        }
    }
}

pub struct Practice {
    scenario: Scenario,
    steps: Vec<Step>,
    index: usize,
    pub last_key: Option<Target>,
    pub entered_channel: Option<u16>,
    peer: Option<Box<Station>>,
}

impl Practice {
    fn step(&self) -> Option<Step> {
        self.steps.get(self.index).copied()
    }
}

impl Station {
    pub fn tutorial_menu(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        if ui
            .button(if de {
                "Geführter Ruf (Englisch)"
            } else {
                "Guide me through a call"
            })
            .clicked()
        {
            self.start_lesson();
            ui.close();
        }
        ui.menu_button(
            if de {
                "Übungen (Englisch)"
            } else {
                "Practice scenarios"
            },
            |ui| {
                for &(group, scenarios) in CATALOG {
                    ui.menu_button(group, |ui| {
                        for &scenario in scenarios {
                            if ui.button(scenario.title()).clicked() {
                                self.start_scenario(scenario);
                                ui.close();
                            }
                        }
                    });
                }
            },
        );
    }

    pub fn start_lesson(&mut self) {
        self.start_scenario(Scenario::Harbour);
    }

    fn start_scenario(&mut self, scenario: Scenario) {
        let audio = if self.settings.sounds
            && self.audio.is_some()
            && matches!(
                scenario,
                Scenario::Controls | Scenario::Incoming(_) | Scenario::Queue
            ) {
            Audio::open()
        } else {
            None
        };
        let mut radio = Self::practice_radio(scenario, audio);
        radio.settings.speech.clone_from(&self.settings.speech);
        self.speech = Default::default();
        radio.artwork.clone_from(&self.artwork);
        self.lesson = Some(Box::new(radio));
    }

    fn practice_radio(scenario: Scenario, audio: Option<Audio>) -> Self {
        let mut settings = Settings {
            ship: SHIP.into(),
            group: FLEET.into(),
            sounds: audio.is_some(),
            ..Default::default()
        };
        settings.directory.insert("Beacon".into(), BEACON.into());
        settings
            .directory
            .insert("Harbour".into(), settings.shore.clone());
        let mut radio = Self::new(settings, None, true);
        radio.audio = audio;
        scenario.prepare(&mut radio);
        let steps = scenario.steps();
        radio.page = steps[0].page();
        radio.practice = Some(Practice {
            scenario,
            steps,
            index: 0,
            last_key: None,
            entered_channel: None,
            peer: None,
        });
        radio
    }

    fn practice_incoming(&mut self, kind: CallType) {
        let form = Composer {
            kind,
            target: if kind == CallType::Group { FLEET } else { SHIP }.into(),
            channel: 72,
            nature: 3,
        };
        let call = form
            .call(&self.settings.shore, "", self.shore_fix())
            .expect("valid practice call");
        self.send_shore(call);
    }

    fn next_step(&mut self) {
        let p = self.practice.as_mut().unwrap();
        p.index += 1;
        p.last_key = None;
        if let Some(next) = p.step() {
            self.page = next.page();
        }
    }

    fn practice_peer(&mut self, ctx: &egui::Context) {
        let Some(hub) = &self.hub else {
            return;
        };
        let p = self.practice.as_mut().unwrap();
        let peer = p.peer.get_or_insert_with(|| {
            self.settings.remote = hub.address();
            let settings = Settings {
                ship: BEACON.into(),
                sounds: false,
                ..Default::default()
            };
            let mut ship = Self::new(settings, None, true);
            ship.dialing = Some(Connection::dial(self.settings.remote.clone()));
            Box::new(ship)
        });
        peer.tick(ctx);
        if !peer.inbox.is_empty() {
            peer.accept();
        }
        if peer.link.is_none() && peer.dialing.is_none() {
            self.notice = format!("Beacon: {} Restart the exercise to reconnect.", peer.notice);
        }
    }

    fn update_practice(&mut self, ctx: &egui::Context) {
        let p = self.practice.as_ref().unwrap();
        if let Scenario::Incoming(kind) = p.scenario
            && p.index == 0
            && self.powered
            && self.inbox.is_empty()
        {
            self.notice =
                "Harbour is calling again. Silence the alarm before accepting the call.".into();
            self.practice_incoming(kind);
        }
        if self.practice.as_ref().unwrap().scenario == Scenario::Network {
            self.practice_peer(ctx);
        }
        while let Some(step) = self.practice.as_ref().unwrap().step() {
            if matches!(step, Step::Reply)
                && self.practice.as_ref().unwrap().scenario != Scenario::Network
                && let Some((call, time)) = &self.waiting
                && time.elapsed() >= Duration::from_secs(2)
            {
                if call.destination == Destination::Station(BEACON.into()) {
                    let reply = call.acknowledgement(BEACON, "", self.shore_fix(), call.channel);
                    self.receive(reply);
                } else {
                    self.acknowledge_shore();
                }
            }
            if !step.reached(self) {
                self.page = step.page();
                break;
            }
            self.next_step();
        }
    }

    pub fn lesson_tip(&self) -> Tip {
        let p = self.practice.as_ref().unwrap();
        let Some(step) = p.step() else {
            return if p.scenario == Scenario::Harbour && self.speech.finished_call_on(24) {
                (
                    None,
                    "Harbour replied on channel 24. Continue the conversation or press Finish.",
                )
            } else {
                (None, p.scenario.result())
            };
        };
        let tip = step.tip(self);
        if self.page == Page::Radio && !self.powered && tip.0 != Some(Target::Power) {
            return hint(Target::Power, "Turn VOL up to resume the exercise.");
        }
        if matches!(step, Step::Reply | Step::Clock) && self.waiting.is_none() {
            return (
                None,
                "The pending call was cleared. Click Restart to try the exercise again.",
            );
        }
        tip
    }

    fn advance_clock(&mut self, ctx: &egui::Context) {
        if let Some((call, sent)) = &mut self.waiting
            && call.category == Category::Distress
        {
            *sent -= Duration::from_secs(300);
            self.tick(ctx);
            let repeated = self
                .log
                .front()
                .is_some_and(|entry| entry.route == "Repeat TX");
            if repeated != self.settings.exam {
                self.notice = if repeated {
                    "Five minutes elapsed. The log shows Repeat TX."
                } else {
                    "Five minutes elapsed in exam mode. The log shows a single transmission."
                }
                .into();
                self.next_step();
            }
        }
    }

    pub fn lesson_view(&mut self, ui: &mut Ui) -> bool {
        self.update_practice(ui.ctx());
        let p = self.practice.as_ref().unwrap();
        let scenario = p.scenario;
        let step = p.step();
        let phase_index = p.index;
        let (target, tip) = self.lesson_tip();
        let mut restart = false;
        let mut exit = false;
        egui::Frame::new()
            .fill(Color32::from_rgb(48, 47, 37))
            .inner_margin(8)
            .corner_radius(6)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GOLD, format!("Practice · {}", scenario.title()));
                    restart = ui.small_button("Restart").clicked();
                    exit = ui
                        .small_button(if step.is_none() {
                            "Finish"
                        } else {
                            "End tutorial"
                        })
                        .clicked();
                });
                if scenario == Scenario::Harbour {
                    let phases = ["1 · Send digital call", "2 · Wait for channel 24", "3 · Call Harbour by voice"];
                    ui.horizontal_wrapped(|ui| {
                        for (index, phase) in phases.iter().enumerate() {
                            if step.is_some() && index == phase_index {
                                ui.strong(*phase);
                            } else {
                                ui.weak(*phase);
                            }
                        }
                    });
                    if !self.settings.speech.can_call_station() {
                        ui.small("For the voice step, enable speech practice and set an API URL, a station reply model and a speech-to-text model in File → Settings.");
                    } else if self.settings.speech.stt_model().is_empty() {
                        ui.small("Typed calls are available. Add a speech-to-text model in File → Settings to use the microphone.");
                    }
                    if matches!(step, Some(Step::Send(_) | Step::Reply)) {
                        self.speech.speaking_guide_ui(ui, &mut self.notice);
                    }
                }
                ui.label(
                    egui::RichText::new(tip)
                        .size(15.0)
                        .color(Color32::from_rgb(245, 241, 226)),
                );
                if matches!(step, Some(Step::CallHarbourByVoice))
                    && ui.small_button("Skip voice call").clicked()
                {
                    self.speech = Default::default();
                    self.next_step();
                }
                if matches!(step, Some(Step::Read(..))) && ui.button("Finish review").clicked() {
                    self.next_step();
                }
                if matches!(step, Some(Step::Clock)) && ui.button("Advance five minutes").clicked()
                {
                    self.advance_clock(ui.ctx());
                }
            });
        if restart {
            self.silence();
            let mut radio = Self::practice_radio(scenario, self.audio.take());
            radio.settings.speech.clone_from(&self.settings.speech);
            radio.artwork = self.artwork.take();
            *self = radio;
            return false;
        }
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        egui::ScrollArea::vertical()
            .id_salt(self.page as u8)
            .show(ui, |ui| {
                let harbour_voice = matches!(step, Some(Step::CallHarbourByVoice) | None)
                    && self.powered
                    && self.channel == 24
                    && self.settings.speech.can_call_station();
                if scenario != Scenario::Harbour || harbour_voice {
                    self.speech.practice_ui(
                        ui,
                        &self.settings.speech,
                        self.channel,
                        Some(scenario.title()),
                        Some(tip),
                    );
                } else {
                    self.speech.read_step_ui(ui, &self.settings.speech, tip);
                }
                match self.page {
                    Page::Radio => self.faceplate(ui, target),
                    Page::Shore => self.shore_view(ui),
                    Page::Network => self.network_view(ui),
                    Page::Directory => self.directory_view(ui),
                    Page::Settings => self.settings_view(ui),
                    Page::Position => self.position_view(ui),
                    Page::Log => self.log_view(ui),
                }
            });
        exit
    }
}

#[cfg(test)]
mod tests;
