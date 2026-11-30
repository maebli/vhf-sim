use super::*;
use egui::{Event, Pos2, Shape};

#[derive(Default)]
struct Screen {
    labels: Vec<(String, egui::Rect)>,
    ring: Option<Pos2>,
}

struct Operator {
    radio: Station,
    ctx: egui::Context,
    screen: Screen,
    scenario: Scenario,
}

impl Operator {
    fn new(scenario: Scenario) -> Self {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        Self {
            radio: Station::practice_radio(scenario, None),
            ctx,
            screen: Default::default(),
            scenario,
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1000.0, 1200.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            if self.radio.practice.is_some() {
                self.radio.tick(ui.ctx());
                self.radio.lesson_view(ui);
            } else {
                eframe::App::ui(&mut self.radio, ui, &mut eframe::Frame::_new_kittest());
            }
        });
        self.screen = Screen::default();
        for shape in output.shapes.drain(..) {
            match shape.shape {
                Shape::Circle(c) if c.stroke.color == GOLD => self.screen.ring = Some(c.center),
                Shape::Text(t) => self
                    .screen
                    .labels
                    .push((t.galley.text().to_owned(), t.visual_bounding_rect())),
                _ => (),
            }
        }
        output.drop_without_applying_deltas();
    }

    fn press(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }

    fn click(&mut self, pos: Pos2) {
        self.press(pos, true);
        self.press(pos, false);
    }

    fn label(&self, name: &str) -> egui::Rect {
        self.screen
            .labels
            .iter()
            .rev()
            .find(|(text, _)| text == name)
            .unwrap_or_else(|| {
                panic!(
                    "{}: missing {name} in {:?}",
                    self.scenario.title(),
                    self.screen.labels
                )
            })
            .1
    }

    fn button(&mut self, name: &str) {
        self.click(self.label(name).center());
    }

    fn type_value(&mut self, pos: Pos2, value: &str) {
        self.click(pos);
        self.frame(vec![
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
            Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
            Event::Text(value.into()),
        ]);
        self.frame(vec![]);
    }

    fn fill(&mut self, label: &str, value: &str) {
        self.type_value(
            self.label(label).right_center() + egui::vec2(19.0, 0.0),
            value,
        );
    }

    fn operate_ring(&mut self, key: Target, index: usize) {
        let mut pos = self.screen.ring.expect("visible target");
        match key {
            Target::Power | Target::Squelch => {
                pos.x += if self.scenario == Scenario::Controls && index == 4 {
                    -12.0
                } else {
                    12.0
                };
                self.click(pos);
            }
            Target::Distress => {
                if self.scenario == Scenario::AbortDistress {
                    self.press(pos, self.radio.hold.is_none());
                } else {
                    self.press(pos, true);
                    *self.radio.hold.as_mut().expect("distress button held") -=
                        Duration::from_secs(5);
                    self.frame(vec![]);
                    self.press(pos, false);
                }
            }
            Target::Watch if self.radio.dual.is_some() && index == 1 => {
                *self.radio.dual.as_mut().unwrap() -= Duration::from_secs(2);
            }
            _ => self.click(pos),
        }
    }

    fn operate_page(&mut self, index: usize) {
        use Scenario::*;
        match (self.scenario, index) {
            (Position, 0) | (NoFixDistress, 0) => self.button("Signal lost"),
            (Position, 1) if self.radio.settings.mode != crate::station::PositionMode::Manual => {
                self.button("Manual fix")
            }
            (Position, 1) => self.button("Position available"),
            (Position, 2) => {
                self.fill("Latitude °N", "50.5");
                self.fill("Longitude °E", "-1.5");
                self.button("Position & time");
            }
            (Position, 3) => self.button("GPS simulator"),
            (Import | BadChecksum, 0)
                if !self
                    .screen
                    .labels
                    .iter()
                    .any(|(s, _)| s == "Apply sentence") =>
            {
                self.button("Import NMEA RMC fix")
            }
            (Import | BadChecksum, 0) => self.button("Apply sentence"),
            (BadChecksum, 1) => {
                let sentence = self.label(&RMC.replace("*6A", "*00"));
                self.type_value(sentence.left_center() + egui::vec2(10.0, 0.0), RMC);
                self.button("Apply sentence");
            }
            (Directory, 0) => {
                self.fill("Name", "Pilot");
                self.fill("MMSI", BEACON);
                self.button("Save station");
            }
            (Directory, 1) if self.radio.editing_contact.is_none() => self.button("Edit"),
            (Directory, 1) => {
                self.fill("Name", "Pilot boat");
                self.button("Save station");
            }
            (Directory, 2) => self.button("Call"),
            (Directory, 4) => self.button("Remove"),
            (Identity, 0) => self.fill("Vessel MMSI", SHIP),
            (Identity, 1) => self.fill("Group MMSI", FLEET),
            (Exam, 0) => self.button("Exam mode · suppress repeat distress calls"),
            (Reset, 1) => self.button("Cancel"),
            (Reset, _) if self.radio.reset => self.button("Reset station"),
            (Reset, _) => self.button("Factory reset…"),
            (Shore, 1) => self.button("Acknowledge"),
            (Shore, 2) => {
                self.button("CH 06");
                self.frame(vec![]);
                self.frame(vec![
                    Event::PointerMoved(self.label("CH 15").center()),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        source: egui::MouseWheelSource::Wheel,
                        phase: egui::TouchPhase::Move,
                        delta: egui::vec2(0.0, -200.0),
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
                for _ in 0..12 {
                    self.frame(vec![]);
                }
                self.button("CH 72");
                self.frame(vec![]);
                self.button("Send from shore");
            }
            (AddressFilter, 1) if self.radio.shore_form.target != FLEET => {
                self.button("Address this vessel")
            }
            (AddressFilter, _) => self.button("Send from shore"),
            (Network, 0) => self.button("Start hub"),
            (Network, 1) if self.radio.link.is_none() && self.radio.dialing.is_none() => {
                self.button("Connect")
            }
            (Network, 1) => std::thread::sleep(Duration::from_millis(2)),
            (Network, 4) => self.button("Disconnect"),
            (Network, 5) => self.button("Stop hub"),
            _ => panic!("{}: unexpected page at step {index}", self.scenario.title()),
        }
    }

    fn finish(&mut self) {
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while std::time::Instant::now() < deadline {
            self.frame(vec![]);
            let p = self.radio.practice.as_ref().unwrap();
            let Some(step) = p.step() else {
                return;
            };
            let index = p.index;
            if let Some(key) = self.radio.lesson_tip().0 {
                self.operate_ring(key, index);
            } else {
                match step {
                    Step::Read(..) => self.button("Finish review"),
                    Step::Clock => self.button("Advance five minutes"),
                    Step::Reply if self.scenario == Scenario::Network => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Step::Reply => self.radio.waiting.as_mut().unwrap().1 -= Duration::from_secs(3),
                    _ => self.operate_page(index),
                }
            }
        }
        panic!(
            "{} stalled: {} ({})",
            self.scenario.title(),
            self.radio.lesson_tip().1,
            self.radio.notice
        );
    }
}

#[test]
fn every_listed_exercise_reaches_its_finish_screen() {
    for &(_, scenarios) in CATALOG {
        for &scenario in scenarios {
            let mut operator = Operator::new(scenario);
            operator.finish();
            assert!(
                operator.screen.labels.iter().any(|(s, _)| s == "Finish"),
                "{}",
                scenario.title()
            );
        }
    }
}

#[test]
fn a_pause_or_wrong_channel_does_not_pass_the_rejection_exercise() {
    let mut operator = Operator::new(Scenario::InvalidChannel);
    operator.radio.panel_key('7');
    operator.radio.entered -= Duration::from_secs(4);
    operator.frame(vec![]);
    assert_eq!(operator.radio.lesson_tip().0, Some(Target::Digit(7)));
    for key in ['9', '9', 'E'] {
        operator.radio.panel_key(key);
    }
    operator.frame(vec![]);
    assert_eq!(operator.radio.practice.as_ref().unwrap().index, 0);
    operator.finish();
}

#[test]
fn answering_early_replays_the_incoming_call() {
    let mut operator = Operator::new(Scenario::Incoming(CallType::Individual));
    operator.radio.soft_key(0);
    operator.frame(vec![]);
    assert_eq!(operator.radio.inbox.len(), 1);
    assert_eq!(operator.radio.lesson_tip().0, Some(Target::Soft(1)));
    operator.finish();
}

#[test]
fn practice_menu_restart_and_exit_preserve_the_operators_station() {
    let mut operator = Operator::new(Scenario::Tune);
    operator.radio = Station::new(Default::default(), None, true);
    operator.radio.smoke = false;
    operator.radio.tune(6);
    for label in [
        "Practice scenarios",
        "Radio controls",
        "Tune and use dual watch",
    ] {
        operator.frame(vec![]);
        operator.button(label);
    }
    operator.frame(vec![]);
    let radio = operator.radio.lesson.as_mut().expect("practice radio");
    assert!(radio.practice.as_ref().unwrap().scenario == Scenario::Tune);
    radio.tune(72);
    operator.frame(vec![]);
    operator.button("Restart");
    assert_eq!(operator.radio.lesson.as_ref().unwrap().channel, 16);
    operator.frame(vec![]);
    operator.button("End tutorial");
    assert!(operator.radio.lesson.is_none());
    assert_eq!(operator.radio.channel, 6);
    assert!(operator.radio.settings.directory.is_empty() && operator.radio.log.is_empty());
}

#[test]
fn continuous_primary_press_sends_one_distress_alert_after_five_seconds() {
    let mut operator = Operator::new(Scenario::Distress);
    for target in [
        Target::Cover,
        Target::Soft(1),
        Target::Soft(1),
        Target::Soft(1),
    ] {
        operator.frame(vec![]);
        assert_eq!(operator.radio.lesson_tip().0, Some(target));
        operator.click(operator.screen.ring.unwrap());
    }
    operator.frame(vec![]);
    assert_eq!(operator.radio.lesson_tip().0, Some(Target::Distress));
    let button = operator.screen.ring.unwrap();
    operator.press(button, true);
    operator.frame(vec![Event::PointerMoved(Pos2::ZERO)]);
    operator.frame(vec![Event::PointerMoved(button)]);
    assert!(operator.radio.hold.is_none());
    operator.press(button, false);
    assert!(operator.radio.log.is_empty());
    operator.press(button, true);
    let start = operator.radio.hold.expect("countdown started");
    while start.elapsed() < Duration::from_secs(6) {
        operator.frame(vec![]);
        if operator.radio.waiting.is_some() {
            break;
        }
        assert_eq!(operator.radio.hold, Some(start), "continuous press lost");
        std::thread::sleep(Duration::from_millis(30));
    }
    assert!(start.elapsed() >= Duration::from_secs(5));
    let (call, _) = operator
        .radio
        .waiting
        .as_ref()
        .expect("distress alert sent");
    assert_eq!(call.category, Category::Distress);
    operator.frame(vec![]);
    operator.press(button, false);
    assert!(operator.radio.hold.is_none());
    assert_eq!(
        operator
            .radio
            .log
            .iter()
            .filter(|e| e.route == "TX")
            .count(),
        1
    );
}

#[test]
fn guided_call_continues_inline_on_the_assigned_channel() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut operator = Operator::new(Scenario::Harbour);
    let mut settings = Settings::default();
    settings.speech.enabled = true;
    settings.speech.base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    settings.speech.chat_model = "operator".into();
    settings.speech.stt_model = "listener".into();
    operator.radio = Station::new(settings, None, true);
    operator.radio.smoke = false;
    operator.frame(vec![]);
    operator.label("Play speaking guide");
    operator.button("Guide me through a call");
    operator.radio = *operator.radio.lesson.take().unwrap();
    for _ in 0..8 {
        operator.frame(vec![]);
        if operator.radio.waiting.is_some() {
            break;
        }
        let key = operator.radio.lesson_tip().0.unwrap();
        operator.operate_ring(key, 0);
    }
    operator.radio.waiting.as_mut().unwrap().1 -= Duration::from_secs(3);
    operator.frame(vec![]);
    assert_eq!(operator.radio.channel, 24);
    operator.label("3 · Call Harbour by voice");
    operator.label("Record call (up to 30 s)");
    assert!(
        !operator
            .screen
            .labels
            .iter()
            .any(|(s, _)| s == "Finish" || s == "Speech practice")
    );
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = BufReader::new(&socket);
        let mut length = None;
        for line in (&mut request).lines() {
            let line = line.unwrap();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                length = n.parse().ok();
            }
        }
        let mut body = vec![0; length.unwrap()];
        request.read_exact(&mut body).unwrap();
        let body = String::from_utf8(body).unwrap();
        assert!(body.contains("channel 24") && body.contains("Tern calling Harbour"));
        let reply = br#"{"choices":[{"message":{"content":"Tern, reading you clearly. Over."}}]}"#;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            reply.len()
        )
        .unwrap();
        socket.write_all(reply).unwrap();
    });
    operator.type_value(
        operator.label("Practice message or transcript").center(),
        "Tern calling Harbour",
    );
    operator.button("Call station");
    let deadline = std::time::Instant::now() + Duration::from_secs(4);
    while std::time::Instant::now() < deadline {
        operator.frame(vec![]);
        if operator.radio.practice.as_ref().unwrap().step().is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    operator.label("Finish");
    operator.label("Station · CH 24 · Tern, reading you clearly. Over.");
    server.join().unwrap();
}

#[test]
fn position_presets_fill_the_radio_and_nmea_import() {
    use crate::gps;
    let mut operator = Operator::new(Scenario::Position);
    operator.radio = Station::new(Default::default(), None, true);
    operator.radio.smoke = false;
    operator.radio.page = Page::Position;
    operator.frame(vec![]);
    operator.button("Use Sydney Harbour");
    operator.button("Import NMEA RMC fix");
    operator.frame(vec![]);
    operator.button("Fill from simulated GPS and current UTC");
    operator.button("Apply sentence");
    let (latitude, longitude) = gps::SYDNEY_HARBOUR;
    let fix = operator.radio.fix();
    assert_eq!(fix.latitude, Some(latitude));
    assert_eq!(fix.longitude, Some(longitude));
    assert!(gps::valid_time(fix.utc.as_deref().unwrap()));
    operator.radio.settings.gps_lat = 41.0;
    operator.radio.settings.gps_lon = -71.0;
    operator.frame(vec![]);
    operator.button("Use current simulated GPS");
    assert_eq!(operator.radio.settings.manual.latitude, Some(41.0));
    assert_eq!(operator.radio.settings.manual.longitude, Some(-71.0));
}
