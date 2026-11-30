use crate::audio::Audio;
use crate::gps::{self, Fix};
use crate::network::{Connection, Hub};
use crate::protocol::Message;
use crate::radio::{self, Call, Category, Destination};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

pub const PRACTICE_SHORE: &str = "002320001";
pub const PRACTICE_SHIP: &str = "232123456";
pub const PRACTICE_BEACON: &str = "232123457";
pub const PRACTICE_FLEET: &str = "023200001";

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PositionMode {
    Gps,
    Manual,
    Lost,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub ship: String,
    pub group: String,
    pub shore: String,
    pub shore_group: String,
    pub gps_lat: f64,
    pub gps_lon: f64,
    pub mode: PositionMode,
    pub manual: Fix,
    pub shore_fix: Fix,
    pub exam: bool,
    pub sounds: bool,
    pub speech: crate::speech::SpeechSettings,
    pub contrast: bool,
    pub backlight: u8,
    pub key_beeps: bool,
    pub volume: f32,
    pub squelch: f32,
    pub directory: BTreeMap<String, String>,
    pub remote: String,
    pub bind: String,
    pub monitor_all: bool,
    pub german: bool,
    pub gps_time: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ship: String::new(),
            group: String::new(),
            shore: PRACTICE_SHORE.into(),
            shore_group: String::new(),
            gps_lat: 50.8,
            gps_lon: -1.3,
            mode: PositionMode::Gps,
            manual: Fix::default(),
            shore_fix: Fix {
                latitude: Some(50.88),
                longitude: Some(-1.39),
                utc: None,
            },
            exam: false,
            sounds: true,
            speech: Default::default(),
            contrast: false,
            backlight: 5,
            key_beeps: true,
            volume: 0.5,
            squelch: 0.6,
            directory: BTreeMap::new(),
            remote: "127.0.0.1:9540".into(),
            bind: "127.0.0.1:9540".into(),
            monitor_all: false,
            german: false,
            gps_time: String::new(),
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
pub enum Page {
    Radio,
    Position,
    Directory,
    Shore,
    Network,
    Settings,
    Log,
}

#[derive(Clone, Copy, PartialEq)]
pub enum CallType {
    Individual,
    Group,
    Safety,
    Urgency,
    Distress,
}

impl CallType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Individual => "Routine · Individual",
            Self::Group => "Routine · Group",
            Self::Safety => "Safety",
            Self::Urgency => "Urgency",
            Self::Distress => "Distress",
        }
    }
}

pub struct Composer {
    pub kind: CallType,
    pub target: String,
    pub channel: u16,
    pub nature: usize,
}

impl Default for Composer {
    fn default() -> Self {
        Self {
            kind: CallType::Individual,
            target: String::new(),
            channel: 6,
            nature: 0,
        }
    }
}

impl Composer {
    pub fn call(&self, sender: &str, fleet: &str, fix: Fix) -> Result<Call, &'static str> {
        if fix.utc.as_deref().is_some_and(|utc| !gps::valid_time(utc)) {
            return Err("Correct the UTC date and time in the position settings.");
        }
        if !radio::identity(sender) || radio::group(sender) {
            return Err("Set a valid station MMSI in Settings.");
        }
        if !fleet.is_empty() && !radio::group(fleet) {
            return Err("A group MMSI must start with a single zero and contain nine digits.");
        }
        let (category, destination) = match self.kind {
            CallType::Individual
                if radio::identity(&self.target) && !radio::group(&self.target) =>
            {
                (Category::Routine, Destination::Station(self.target.clone()))
            }
            CallType::Group if radio::group(&self.target) => {
                (Category::Routine, Destination::Group(self.target.clone()))
            }
            CallType::Individual | CallType::Group => {
                return Err("Enter a valid destination MMSI.");
            }
            CallType::Safety => (Category::Safety, Destination::All),
            CallType::Urgency => (Category::Urgency, Destination::All),
            CallType::Distress => (Category::Distress, Destination::All),
        };
        let channel = if matches!(category, Category::Distress | Category::Urgency) {
            16
        } else {
            self.channel
        };
        Ok(Call {
            sender: sender.into(),
            group: fleet.into(),
            category,
            destination,
            channel,
            nature: if category == Category::Distress {
                self.nature
            } else {
                0
            },
            fix,
        })
    }
}

pub struct Entry {
    pub time: String,
    pub route: &'static str,
    pub call: Call,
}

pub struct Station {
    pub panel_mode: crate::faceplate::PanelMode,
    pub lesson: Option<Box<Station>>,
    pub practice: Option<crate::tour::Practice>,
    pub guide: crate::guide::Guide,
    pub artwork: Option<crate::faceplate::Artwork>,
    pub settings: Settings,
    pub locked: Option<String>,
    pub page: Page,
    pub powered: bool,
    pub channel: u16,
    pub watts: u16,
    pub dual: Option<Instant>,
    pub digits: String,
    pub entered: Instant,
    pub compose: Option<Composer>,
    pub shore_form: Composer,
    pub shore_inbox: Option<Call>,
    pub inbox: VecDeque<Call>,
    pub received_log: VecDeque<Call>,
    pub waiting: Option<(Call, Instant)>,
    pub log: VecDeque<Entry>,
    pub hold: Option<Instant>,
    pub notice: String,
    pub name: String,
    pub contact: String,
    pub editing_contact: Option<String>,
    pub nmea: String,
    pub hub: Option<Hub>,
    pub link: Option<Connection>,
    pub dialing: Option<Receiver<io::Result<Connection>>>,
    last_pulse: Instant,
    pub audio: Option<Audio>,
    pub speech: crate::speech::Speech,
    pub fullscreen: bool,
    pub smoke: bool,
    pub reset: bool,
}

impl Station {
    pub fn new(settings: Settings, locked: Option<String>, smoke: bool) -> Self {
        let nmea = gps::sample_rmc(settings.gps_lat, settings.gps_lon);
        Self {
            panel_mode: Default::default(),
            lesson: None,
            practice: None,
            guide: Default::default(),
            settings,
            locked,
            page: Page::Radio,
            artwork: None,
            powered: true,
            channel: 16,
            watts: 25,
            dual: None,
            digits: String::new(),
            entered: Instant::now(),
            compose: None,
            shore_form: Composer::default(),
            shore_inbox: None,
            inbox: VecDeque::new(),
            received_log: VecDeque::new(),
            waiting: None,
            log: VecDeque::new(),
            hold: None,
            notice: String::new(),
            name: String::new(),
            contact: String::new(),
            editing_contact: None,
            nmea,
            hub: None,
            link: None,
            dialing: None,
            last_pulse: Instant::now(),
            speech: Default::default(),
            audio: if smoke { None } else { Audio::open() },
            fullscreen: false,
            smoke,
            reset: false,
        }
    }

    pub fn ship(&self) -> &str {
        self.locked.as_deref().unwrap_or(&self.settings.ship)
    }

    pub fn fix(&self) -> Fix {
        match self.settings.mode {
            PositionMode::Gps => Fix {
                latitude: Some(self.settings.gps_lat),
                longitude: Some(self.settings.gps_lon),
                utc: if self.settings.gps_time.is_empty() {
                    Some(gps::now())
                } else {
                    Some(self.settings.gps_time.clone())
                },
            },
            PositionMode::Manual => self.settings.manual.clone(),
            PositionMode::Lost => Fix::default(),
        }
    }

    pub fn shore_fix(&self) -> Fix {
        let mut fix = self.settings.shore_fix.clone();
        fix.utc.get_or_insert_with(gps::now);
        fix
    }

    pub fn tune(&mut self, channel: u16) {
        if radio::voice_channel(channel) {
            self.channel = channel;
            if radio::low_power(channel) {
                self.watts = 1;
            }
            if channel == 16 {
                self.watts = 25;
            }
            self.dual = None;
            self.digits.clear();
        } else {
            self.notice = "Select a voice channel from 01–28, 60–69, or 71–88.".into();
        }
    }

    pub fn power(&mut self) {
        self.panel_mode = Default::default();
        self.powered = !self.powered;
        self.tune(16);
        self.compose = None;
        self.hold = None;
        self.waiting = None;
        self.inbox.clear();
        self.silence();
    }

    pub fn key(&self) {
        if self.settings.sounds
            && self.settings.key_beeps
            && self.powered
            && let Some(audio) = &self.audio
        {
            audio.key();
        }
    }

    pub fn silence(&mut self) {
        if let Some(audio) = &mut self.audio {
            audio.silence();
        }
    }

    pub fn digit(&mut self, n: char) {
        self.key();
        if self.digits.len() >= 2 {
            self.digits.clear();
        }
        self.digits.push(n);
        self.entered = Instant::now();
    }

    pub fn enter(&mut self) {
        if let Ok(n) = self.digits.parse() {
            if let Some(practice) = &mut self.practice {
                practice.entered_channel = Some(n);
            }
            self.tune(n);
        }
        self.digits.clear();
    }

    fn record(&mut self, route: &'static str, call: Call) {
        self.log.push_front(Entry {
            time: gps::now(),
            route,
            call,
        });
        self.log.truncate(100);
    }

    pub(crate) fn receive(&mut self, call: Call) {
        if !self.powered || !call.destination.matches(self.ship(), &self.settings.group) {
            return;
        }
        if call.category == Category::Ack {
            if self
                .waiting
                .as_ref()
                .is_some_and(|(sent, _)| sent.accepts_ack(&call))
            {
                self.waiting = None;
                self.tune(call.channel);
                self.notice = format!(
                    "Acknowledged by {}. Tuned to CH {:02}.",
                    call.sender, call.channel
                );
                self.record("RX", call);
            }
            return;
        }
        self.received_log.push_front(call.clone());
        self.received_log.truncate(16);
        if self.inbox.len() < 32 {
            if self.inbox.is_empty()
                && self.settings.sounds
                && let Some(audio) = &mut self.audio
            {
                audio.alert(call.category);
            }
            self.inbox.push_back(call.clone());
        }
        self.record("RX", call);
    }

    fn relay(&mut self, call: Call) {
        if let Some(link) = &mut self.link {
            if let Err(err) = link.send(Message::Call(call).encode()) {
                self.notice = err.to_string();
            }
        } else if self.settings.monitor_all
            || call
                .destination
                .matches(&self.settings.shore, &self.settings.shore_group)
        {
            self.shore_inbox = Some(call);
        }
    }

    pub fn transmit(&mut self, call: Call) {
        if call.expects_ack() {
            self.waiting = Some((call.clone(), Instant::now()));
        } else {
            self.tune(call.channel);
        }
        self.panel_mode = Default::default();
        self.record("TX", call.clone());
        self.relay(call);
        self.compose = None;
        self.hold = None;
    }

    pub fn acknowledge_shore(&mut self) {
        let Some(call) = &self.shore_inbox else {
            return;
        };
        if !call.expects_ack() {
            return;
        }
        if !radio::identity(&self.settings.shore) || radio::group(&self.settings.shore) {
            self.notice = "Set a valid shore MMSI.".into();
            return;
        }
        let channel = if call.category == Category::Routine && self.settings.shore.starts_with("00")
        {
            24
        } else {
            call.channel
        };
        let reply = call.acknowledgement(
            &self.settings.shore,
            &self.settings.shore_group,
            self.shore_fix(),
            channel,
        );
        self.send_shore(reply);
        self.shore_inbox = None;
    }

    pub fn send_shore(&mut self, call: Call) {
        self.record("Shore TX", call.clone());
        self.receive(call);
    }

    pub fn accept(&mut self) {
        if let Some(call) = self.inbox.pop_front() {
            self.silence();
            if call.category == Category::Routine
                && matches!(call.destination, Destination::Station(_))
            {
                let reply = call.acknowledgement(
                    self.ship(),
                    &self.settings.group,
                    self.fix(),
                    call.channel,
                );
                self.record("TX", reply.clone());
                self.relay(reply);
            }
            self.tune(call.channel);
            if let Some(next) = self.inbox.front()
                && self.settings.sounds
                && let Some(audio) = &mut self.audio
            {
                audio.alert(next.category);
            }
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.page == Page::Radio || self.practice.is_some() {
            self.speech.update();
        } else {
            self.speech = Default::default();
        }
        if let Some(rx) = &self.dialing
            && let Ok(result) = rx.try_recv()
        {
            self.dialing = None;
            match result {
                Ok(mut link) => {
                    let _ = link.send(
                        Message::Presence(self.ship().into(), self.settings.group.clone()).encode(),
                    );
                    self.last_pulse = Instant::now();
                    self.link = Some(link);
                    self.notice = "Connected to hub.".into();
                }
                Err(e) => self.notice = format!("Connection failed: {e}"),
            }
        }
        if let Some(hub) = &mut self.hub
            && let Err(err) = hub.pump()
        {
            self.notice = err.to_string();
            self.hub = None;
        }
        if self.link.is_some() && self.last_pulse.elapsed() >= Duration::from_secs(3) {
            let pulse = Message::Presence(self.ship().into(), self.settings.group.clone()).encode();
            if let Some(link) = &mut self.link
                && let Err(err) = link.send(pulse)
            {
                self.notice = err.to_string();
                self.link = None;
            }
            self.last_pulse = Instant::now();
        }
        if let Some(link) = &mut self.link {
            match link.pump() {
                Ok(frames) => {
                    for frame in frames {
                        if let Some(Message::Call(call)) = Message::decode(&frame) {
                            self.receive(call);
                        }
                    }
                }
                Err(e) => {
                    self.link = None;
                    self.notice = format!("Disconnected: {e}");
                }
            }
        }
        if !self.settings.exam
            && let Some((call, sent)) = &mut self.waiting
            && call.category == Category::Distress
            && sent.elapsed() >= Duration::from_secs(300)
        {
            *sent = Instant::now();
            let repeat = call.clone();
            self.record("Repeat TX", repeat.clone());
            self.relay(repeat);
        }
        if self.panel_mode != crate::faceplate::PanelMode::Channel
            && self.entered.elapsed() >= Duration::from_secs(3)
        {
            self.digits.clear();
        }
        if let Some(audio) = &self.audio {
            let on = self.powered && self.settings.sounds;
            audio.levels(
                if on { self.settings.volume } else { 0.0 },
                on && self.settings.squelch < 0.5,
            );
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.link.is_some() || self.hub.is_some() || self.hold.is_some() {
                30
            } else {
                125
            },
        ));
    }
}
