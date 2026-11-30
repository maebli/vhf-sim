use crate::gps::{self, Fix};
use crate::network::Hub;
use crate::protocol::{Message, SIZE};
use crate::radio::{Category, Destination};
use crate::station::{CallType, Composer, PositionMode, Settings, Station};
use eframe::egui;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

const SHIP: &str = "232123456";
const COAST: &str = "002320001";

fn station() -> Station {
    Station::new(
        Settings {
            ship: SHIP.into(),
            group: "023200001".into(),
            ..Default::default()
        },
        None,
        true,
    )
}

fn routine() -> crate::radio::Call {
    Composer {
        target: COAST.into(),
        ..Default::default()
    }
    .call(SHIP, "", Fix::default())
    .unwrap()
}

#[test]
fn emergency_and_low_power_channels() {
    let mut station = station();
    for channel in [15, 17, 75, 76] {
        station.tune(16);
        assert_eq!(station.watts, 25);
        station.tune(channel);
        assert_eq!(station.watts, 1);
    }
    for invalid in [0, 29, 59, 70, 89] {
        station.tune(invalid);
        assert_eq!(station.channel, 76);
    }
}

#[test]
fn routine_acknowledgement_matches_both_stations() {
    let mut station = station();
    let call = routine();
    station.transmit(call.clone());
    assert_eq!(station.shore_inbox.as_ref().unwrap().sender, SHIP);
    let mut reply = call.acknowledgement("002320002", "", Fix::default(), 24);
    station.send_shore(reply.clone());
    assert!(station.waiting.is_some());
    reply.sender = COAST.into();
    reply.destination = Destination::Station("232000002".into());
    station.send_shore(reply.clone());
    assert!(station.waiting.is_some());
    reply.destination = Destination::Station(SHIP.into());
    station.send_shore(reply);
    assert!(station.waiting.is_none());
    assert_eq!(station.channel, 24);
}

#[test]
fn group_filter_and_radio_power_apply_to_incoming_calls() {
    let mut station = station();
    let mut form = Composer {
        kind: CallType::Group,
        target: "023200002".into(),
        ..Default::default()
    };
    station.send_shore(form.call(COAST, "", Fix::default()).unwrap());
    assert!(station.inbox.is_empty());
    form.target.clone_from(&station.settings.group);
    let group_call = form.call(COAST, "", Fix::default()).unwrap();
    station.send_shore(group_call.clone());
    assert_eq!(station.inbox.len(), 1);
    station.accept();
    assert_eq!(station.channel, 6);
    assert!(station.shore_inbox.is_none());
    station.power();
    station.send_shore(group_call);
    assert!(station.inbox.is_empty());
}

#[test]
fn distress_repeat_stops_in_exam_mode_or_after_ack() {
    let mut station = station();
    let alert = Composer {
        kind: CallType::Distress,
        nature: 3,
        ..Default::default()
    }
    .call(SHIP, "", Fix::default())
    .unwrap();
    station.transmit(alert.clone());
    station.waiting.as_mut().unwrap().1 = Instant::now() - Duration::from_secs(301);
    station.settings.exam = true;
    let ctx = egui::Context::default();
    station.tick(&ctx);
    assert_eq!(station.log.len(), 1);
    station.settings.exam = false;
    station.tick(&ctx);
    assert_eq!(station.log.len(), 2);
    station.send_shore(alert.acknowledgement(COAST, "", Fix::default(), 16));
    assert!(station.waiting.is_none());
}

#[test]
fn rmc_checks_checksum_time_and_hemisphere() {
    let fix =
        gps::rmc("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A").unwrap();
    assert!((fix.latitude.unwrap() - 48.1173).abs() < 0.00001);
    assert_eq!(fix.utc.as_deref(), Some("1994-03-23 12:35:19"));
    assert_eq!(gps::coordinate(fix.longitude.unwrap(), false), "011-31E");
    assert!(
        gps::rmc("$GPRMC,123519,A,4807.038,N,01131.000,W,022.4,084.4,230394,003.1,W*6A").is_err()
    );
    assert!(gps::parse_coordinate("180-01E", false).is_none());
    assert_eq!(gps::parse_coordinate("180-00W", false), Some(-180.0));
    assert!(!gps::valid_time("2025-02-29 12:00:00"));
}

#[test]
fn lost_gps_has_no_coordinates_or_time_on_the_wire() {
    let mut station = station();
    station.settings.mode = PositionMode::Lost;
    let mut call = routine();
    call.fix = station.fix();
    let wire = Message::Call(call).encode();
    assert_eq!(&wire[2..8], &[0; 6]);
    let Some(Message::Call(decoded)) = Message::decode(&wire) else {
        panic!("valid legacy message")
    };
    assert!(
        decoded.fix.latitude.is_none()
            && decoded.fix.longitude.is_none()
            && decoded.fix.utc.is_none()
    );
}

#[test]
fn legacy_network_byte_order_and_validation() {
    let mut wire = [0u8; 89];
    wire[47..56].copy_from_slice(SHIP.as_bytes());
    wire[79..88].copy_from_slice(COAST.as_bytes());
    wire[67..79].copy_from_slice(&[0, 70, 0, 6, 0, 25, 0, 1, 0, 3, 0, 0]);
    assert_eq!(Message::Call(routine()).encode(), wire);
    let Some(Message::Call(call)) = Message::decode(&wire) else {
        panic!("legacy packet")
    };
    assert_eq!(call.category, Category::Routine);
    assert_eq!(call.destination, Destination::Station(COAST.into()));
    wire[56] = b'0';
    assert!(Message::decode(&wire).is_none());
}

#[test]
fn tcp_hub_reassembles_split_and_coalesced_frames_without_echo() {
    let mut hub = Hub::start("127.0.0.1:0").unwrap();
    let mut ship = TcpStream::connect(hub.address()).unwrap();
    let mut other = TcpStream::connect(hub.address()).unwrap();
    ship.set_nodelay(true).unwrap();
    ship.set_nonblocking(true).unwrap();
    other.set_nonblocking(true).unwrap();
    let frame = Message::Call(routine()).encode();
    let split = SIZE / 2;
    ship.write_all(&frame[..split]).unwrap();
    hub.pump().unwrap();
    let mut data = [0; SIZE * 2];
    assert_eq!(
        other.read(&mut data).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let mut tail = frame[split..].to_vec();
    tail.extend(frame);
    ship.write_all(&tail).unwrap();
    let stop = Instant::now() + Duration::from_secs(4);
    let mut received = 0;
    while received < data.len() && Instant::now() < stop {
        hub.pump().unwrap();
        match other.read(&mut data[received..]) {
            Ok(n) => received += n,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Err(e) => panic!("{e}"),
        }
    }
    assert_eq!(received, data.len());
    assert_eq!(&data[..SIZE], &frame);
    assert_eq!(&data[SIZE..], &frame);
    assert_eq!(
        ship.read(&mut data).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn first_run_reads_the_original_qt_station_profile() {
    let settings = crate::legacy::parse(
        "[vhf]\nmmsi=232123456\ngroup=000000000\nlat=50-48N\nlon=001-18W\n[com]\nhost=localhost\nport=9540\n[global]\nlang=de_DE\nexam_mode=true\n[dir]\n1\\name=Harbour\n1\\mmsi=002320001\nsize=1",
    );
    assert_eq!(settings.ship, SHIP);
    assert!(settings.group.is_empty() && settings.german && settings.exam);
    assert_eq!(settings.directory["Harbour"], COAST);
    assert_eq!(settings.remote, "localhost:9540");
    assert_eq!(settings.manual.longitude, Some(-1.3));
}

#[test]
fn faceplate_controls_follow_the_artwork_at_two_sizes() {
    for width in [510.0, 1536.0] {
        let mut radio = station();
        let ctx = egui::Context::default();
        let frame = |radio: &mut Station, events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, width * 0.5),
                )),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| radio.faceplate(ui, None))
                .drop_without_applying_deltas();
        };
        let press = |radio: &mut Station, x, y, pressed| {
            let pos = egui::pos2(x * width / 2043.0, y * width / 2043.0);
            frame(
                radio,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        };
        let click = |radio: &mut Station, x, y| {
            frame(radio, Vec::new());
            press(radio, x, y, true);
            press(radio, x, y, false);
        };
        radio.start_lesson();
        let mut practice = radio.lesson.take().unwrap();
        frame(&mut radio, Vec::new());
        click(&mut radio, 966.0, 487.0);
        click(&mut radio, 1103.0, 169.0);
        click(&mut radio, 1238.0, 646.0);
        assert_eq!(radio.channel, 72);
        click(&mut radio, 535.0, 646.0);
        assert_eq!(radio.watts, 1);
        click(&mut radio, 604.0, 522.0);
        assert!(radio.dual.is_some());
        click(&mut radio, 414.0, 522.0);
        assert_eq!((radio.channel, radio.watts), (16, 25));
        assert!(radio.dual.is_none());
        click(&mut radio, 724.0, 646.0);
        assert_eq!(radio.settings.backlight, 0);
        click(&mut radio, 1490.0, 129.0);
        assert!((radio.settings.volume - 0.6).abs() < 0.001);
        click(&mut radio, 1490.0, 626.0);
        assert!((radio.settings.squelch - 0.7).abs() < 0.001);
        click(&mut radio, 831.0, 83.0);
        assert!(radio.compose.is_none());
        click(&mut radio, 831.0, 244.0);
        assert!(
            radio
                .compose
                .as_ref()
                .is_some_and(|form| form.kind == CallType::Individual)
        );
        click(&mut radio, 966.0, 646.0);
        assert!(radio.compose.is_none());
        click(&mut radio, 1410.0, 380.0);
        assert!(
            radio
                .compose
                .as_ref()
                .is_some_and(|form| form.kind == CallType::Distress)
        );
        frame(&mut radio, Vec::new());
        press(&mut radio, 1397.0, 380.0, true);
        assert!(radio.hold.is_some());
        press(&mut radio, 1397.0, 380.0, false);
        assert!(radio.hold.is_none() && radio.waiting.is_none() && radio.log.is_empty());
        click(&mut radio, 1590.0, 380.0);
        assert!(radio.compose.is_none());

        frame(&mut practice, Vec::new());
        for (row, y) in [(0, 83.0), (1, 244.0), (1, 244.0), (3, 559.0)] {
            assert_eq!(
                practice.lesson_tip().0,
                Some(crate::tour::Target::Soft(row))
            );
            click(&mut practice, 831.0, y);
            assert!(practice.log.is_empty());
        }
        assert_eq!(practice.lesson_tip().0, Some(crate::tour::Target::Enter));
        click(&mut practice, 1238.0, 646.0);
        let (sent, at) = practice.waiting.as_mut().unwrap();
        assert_eq!(sent.destination, Destination::Station(COAST.into()));
        assert_eq!(sent.channel, 16);
        *at -= Duration::from_secs(3);
        ctx.run_ui(Default::default(), |ui| {
            practice.lesson_view(ui);
        })
        .drop_without_applying_deltas();
        assert_eq!(practice.channel, 24);
        assert!(practice.waiting.is_none());
        assert_eq!(
            practice.log.iter().map(|e| e.route).collect::<Vec<_>>(),
            ["RX", "Shore TX", "TX"]
        );
        assert!(radio.log.is_empty());
    }
}
