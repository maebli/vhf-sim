use crate::gps::{self, Fix};
use crate::network::{Connection, Hub};
use crate::radio::{self, Call, Category, NATURES};
use crate::station::{CallType, Composer, Page, PositionMode, Station};
use eframe::egui::{self, Color32, Ui};

const MINT: Color32 = Color32::from_rgb(143, 227, 197);
const PANEL: Color32 = Color32::from_rgb(28, 44, 53);

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.visuals.panel_fill = Color32::from_rgb(16, 28, 35);
        style.visuals.selection.bg_fill = Color32::from_rgb(43, 100, 91);
    });
}

fn tr<'a>(german: bool, en: &'a str, de: &'a str) -> &'a str {
    if german { de } else { en }
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(8)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn channel_menu(ui: &mut Ui, id: &str, current: &mut u16, channels: impl Iterator<Item = u16>) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("CH {:02}", current))
        .show_ui(ui, |ui| {
            for n in channels {
                ui.selectable_value(current, n, format!("CH {n:02}"));
            }
        });
}

fn fix_line(fix: &Fix) -> String {
    match (fix.latitude, fix.longitude) {
        (Some(lat), Some(lon)) => format!(
            "{}   {}",
            gps::coordinate(lat, true),
            gps::coordinate(lon, false)
        ),
        _ => "—".into(),
    }
}

fn call_details(ui: &mut Ui, call: &Call) {
    ui.strong(format!(
        "{}   ·   CH {:02}",
        call.category.label(),
        call.channel
    ));
    ui.monospace(format!("{}  →  {}", call.sender, call.destination.label()));
    if call.category == Category::Distress {
        ui.label(NATURES[call.nature]);
    }
    if call.fix.latitude.is_some() || call.fix.utc.is_some() {
        ui.small(format!(
            "{}    {} UTC",
            fix_line(&call.fix),
            call.fix.utc.as_deref().unwrap_or("—")
        ));
    }
}

fn edit_id(ui: &mut Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::TextEdit::singleline(value)
                .char_limit(9)
                .desired_width(105.0)
                .font(egui::TextStyle::Monospace),
        );
    });
}

fn form(
    ui: &mut Ui,
    composer: &mut Composer,
    shore: bool,
    directory: &std::collections::BTreeMap<String, String>,
) {
    egui::ComboBox::from_label("Call type")
        .selected_text(composer.kind.label())
        .show_ui(ui, |ui| {
            for kind in [
                CallType::Individual,
                CallType::Group,
                CallType::Safety,
                CallType::Urgency,
                CallType::Distress,
            ] {
                if shore || kind != CallType::Distress || composer.kind == CallType::Distress {
                    ui.selectable_value(&mut composer.kind, kind, kind.label());
                }
            }
        });
    match composer.kind {
        CallType::Individual | CallType::Group => {
            edit_id(ui, "Destination MMSI", &mut composer.target);
            if !directory.is_empty() {
                egui::ComboBox::from_id_salt("address_book")
                    .selected_text("From directory")
                    .show_ui(ui, |ui| {
                        for (name, id) in directory {
                            if radio::group(id) == (composer.kind == CallType::Group) {
                                ui.selectable_value(&mut composer.target, id.clone(), name);
                            }
                        }
                    });
            }
        }
        _ => {
            ui.label("To all stations");
        }
    }
    if composer.kind == CallType::Distress {
        egui::ComboBox::from_label("Nature")
            .selected_text(NATURES[composer.nature])
            .show_ui(ui, |ui| {
                for (i, nature) in NATURES.iter().enumerate() {
                    ui.selectable_value(&mut composer.nature, i, *nature);
                }
            });
    }
    if matches!(composer.kind, CallType::Distress | CallType::Urgency) {
        ui.monospace("CH 16");
    } else {
        ui.horizontal(|ui| {
            ui.label("Working channel");
            channel_menu(
                ui,
                "work",
                &mut composer.channel,
                radio::INTERSHIP.iter().copied(),
            );
        });
    }
}

impl Station {
    fn page_item(&mut self, ui: &mut Ui, page: Page, name: &str) {
        if ui.selectable_label(self.page == page, name).clicked() {
            self.page = page;
            ui.close();
        }
    }

    fn radio_view(&mut self, ui: &mut Ui) {
        ui.strong("Speaking tutorial · Call Harbour");
        ui.label("Follow the radio buttons, then make a voice call on channel 24. Speaking is optional in every other scenario.");
        ui.horizontal_wrapped(|ui| {
            self.tutorial_menu(ui);
            self.speech.speaking_guide_ui(ui, &mut self.notice);
        });
        self.faceplate(ui, None);
        if self.settings.speech.enabled {
            ui.collapsing("Speech practice", |ui| {
                self.speech
                    .practice_ui(ui, &self.settings.speech, self.channel, None, None);
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.small(if self.link.is_some() {
                "TCP online"
            } else {
                "Local station"
            });
            let fix = self.fix();
            ui.small(format!(
                "{}    {} UTC",
                fix_line(&fix),
                fix.utc.as_deref().unwrap_or("—")
            ));
            if self.settings.exam {
                ui.small(tr(self.settings.german, "Exam mode", "Prüfungsmodus"));
            }
        });
        if let Some(call) = self.inbox.front() {
            card(ui, |ui| call_details(ui, call));
        }

        if self.ship().is_empty()
            && ui
                .button("Set station MMSI to enable DSC transmission")
                .clicked()
        {
            self.page = Page::Settings;
        }
    }

    pub(crate) fn open_call(&mut self, kind: CallType) {
        self.dual = None;
        self.panel_mode = crate::faceplate::PanelMode::Dsc;
        self.compose = Some(Composer {
            kind,
            target: self
                .settings
                .directory
                .values()
                .find(|id| !radio::group(id))
                .cloned()
                .unwrap_or_default(),
            ..Default::default()
        });
        self.hold = None;
        self.key();
    }

    pub(crate) fn send_composed(&mut self) {
        let Some(form) = &self.compose else {
            return;
        };
        match form.call(self.ship(), &self.settings.group, self.fix()) {
            Ok(mut call) => {
                if form.kind == CallType::Individual && form.target.starts_with("00") {
                    call.channel = self.channel;
                }
                self.transmit(call);
            }
            Err(err) => self.notice = err.into(),
        }
    }

    pub(crate) fn position_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(
            self.settings.german,
            "Position & time",
            "Position und Zeit",
        ));
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (PositionMode::Gps, tr(de, "GPS simulator", "GPS-Simulator")),
                (
                    PositionMode::Manual,
                    tr(de, "Manual fix", "Manuelle Position"),
                ),
                (PositionMode::Lost, tr(de, "Signal lost", "Signalverlust")),
            ] {
                ui.selectable_value(&mut self.settings.mode, mode, label);
            }
        });
        card(ui, |ui| {
            match self.settings.mode {
                PositionMode::Gps => {
                    if ui
                        .button(tr(de, "Use Sydney Harbour", "Sydney Harbour verwenden"))
                        .clicked()
                    {
                        (self.settings.gps_lat, self.settings.gps_lon) = gps::SYDNEY_HARBOUR;
                    }
                    coordinates(ui, &mut self.settings.gps_lat, &mut self.settings.gps_lon);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr(de, "UTC override", "UTC vorgeben"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.gps_time)
                                .hint_text(tr(de, "System clock", "Systemzeit"))
                                .char_limit(19),
                        );
                    });
                    if ui
                        .small_button(tr(
                            de,
                            "Use current UTC (live)",
                            "Aktuelle UTC verwenden (laufend)",
                        ))
                        .clicked()
                    {
                        self.settings.gps_time.clear();
                    }
                    if !self.settings.gps_time.is_empty()
                        && !gps::valid_time(&self.settings.gps_time)
                    {
                        ui.label("Use YYYY-MM-DD HH:MM:SS.");
                    }
                }
                PositionMode::Manual => {
                    edit_fix(
                        ui,
                        &mut self.settings.manual,
                        (self.settings.gps_lat, self.settings.gps_lon),
                        de,
                    );
                }
                PositionMode::Lost => {
                    ui.label(tr(
                        de,
                        "The radio has no GPS fix.",
                        "Das Funkgerät hat keine GPS-Position.",
                    ));
                }
            }
            ui.monospace(fix_line(&self.fix()));
        });
        ui.collapsing(
            tr(
                de,
                "Import NMEA RMC fix",
                "Position aus NMEA-RMC übernehmen",
            ),
            |ui| {
                if ui
                    .button(tr(
                        de,
                        "Fill from simulated GPS and current UTC",
                        "Aus simuliertem GPS und aktueller UTC ausfüllen",
                    ))
                    .clicked()
                {
                    self.nmea = gps::sample_rmc(self.settings.gps_lat, self.settings.gps_lon);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.nmea)
                        .hint_text("$GPRMC,…*checksum")
                        .char_limit(128),
                );
                if ui
                    .button(tr(de, "Apply sentence", "Datensatz übernehmen"))
                    .clicked()
                {
                    match gps::rmc(&self.nmea) {
                        Ok(fix) => {
                            self.settings.mode = if fix.latitude.is_some() {
                                PositionMode::Manual
                            } else {
                                PositionMode::Lost
                            };
                            self.settings.manual = fix;
                            self.notice = "GPS input applied.".into();
                        }
                        Err(e) => self.notice = e.into(),
                    }
                }
            },
        );
    }

    pub(crate) fn directory_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(
            self.settings.german,
            "Station directory",
            "Stationsverzeichnis",
        ));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.name).char_limit(32));
            });
            edit_id(ui, "MMSI", &mut self.contact);
            if self.editing_contact.is_none()
                && ui
                    .small_button(tr(de, "Fill example contact", "Beispielkontakt einsetzen"))
                    .clicked()
            {
                self.name = "Pilot".into();
                self.contact = crate::station::PRACTICE_BEACON.into();
            }
            ui.horizontal(|ui| {
                if ui
                    .button(tr(de, "Save station", "Station speichern"))
                    .clicked()
                {
                    let name = self.name.trim().to_owned();
                    if name.is_empty() || !radio::identity(&self.contact) {
                        self.notice = "Enter a name and a nine-digit MMSI.".into();
                    } else if self.settings.directory.contains_key(&name)
                        && self.editing_contact.as_ref() != Some(&name)
                    {
                        self.notice = "Station name is already in use.".into();
                    } else {
                        if let Some(old) = self.editing_contact.take() {
                            self.settings.directory.remove(&old);
                        }
                        self.settings.directory.insert(name, self.contact.clone());
                        self.name.clear();
                        self.contact.clear();
                    }
                }
                if self.editing_contact.is_some()
                    && ui.button(tr(de, "Cancel edit", "Abbrechen")).clicked()
                {
                    self.name.clear();
                    self.contact.clear();
                    self.editing_contact = None;
                }
            });
        });
        let mut remove = None;
        let mut call = None;
        for (name, id) in &self.settings.directory {
            ui.horizontal_wrapped(|ui| {
                ui.strong(name);
                ui.monospace(id);
                if ui.button(tr(de, "Edit", "Bearbeiten")).clicked() {
                    self.name.clone_from(name);
                    self.contact.clone_from(id);
                    self.editing_contact = Some(name.clone());
                }
                if ui
                    .add_enabled(
                        self.powered && self.waiting.is_none(),
                        egui::Button::new(tr(de, "Call", "Anrufen")),
                    )
                    .clicked()
                {
                    call = Some(id.clone());
                }
                if ui.button(tr(de, "Remove", "Entfernen")).clicked() {
                    remove = Some(name.clone());
                }
            });
        }
        if let Some(name) = remove {
            self.settings.directory.remove(&name);
        }
        if let Some(id) = call {
            self.open_call(if radio::group(&id) {
                CallType::Group
            } else {
                CallType::Individual
            });
            self.compose.as_mut().unwrap().target = id;
            self.page = Page::Radio;
        }
    }

    pub(crate) fn shore_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(
            self.settings.german,
            "Shore station",
            "Küstenfunkstelle",
        ));
        edit_id(
            ui,
            tr(de, "Station MMSI", "Stations-MMSI"),
            &mut self.settings.shore,
        );
        edit_id(
            ui,
            tr(de, "Group MMSI", "Gruppen-MMSI"),
            &mut self.settings.shore_group,
        );
        if ui
            .small_button(tr(
                de,
                "Fill missing practice MMSIs",
                "Fehlende Übungs-MMSIs einsetzen",
            ))
            .clicked()
        {
            if self.settings.shore.is_empty() {
                self.settings.shore = crate::station::PRACTICE_SHORE.into();
            }
            if self.settings.shore_group.is_empty() {
                self.settings.shore_group = crate::station::PRACTICE_FLEET.into();
            }
        }
        ui.checkbox(
            &mut self.settings.monitor_all,
            tr(de, "Monitor all local calls", "Alle lokalen Rufe empfangen"),
        );
        ui.collapsing(
            tr(de, "Station position and UTC", "Stationsposition und UTC"),
            |ui| {
                edit_fix(
                    ui,
                    &mut self.settings.shore_fix,
                    (self.settings.gps_lat, self.settings.gps_lon),
                    de,
                )
            },
        );
        if self.link.is_some() {
            ui.label(tr(
                de,
                "Vessel transmissions are routed to the connected hub.",
                "Das Funkgerät sendet an die verbundene Zentrale.",
            ));
        }
        if let Some(call) = self.shore_inbox.clone() {
            card(ui, |ui| {
                call_details(ui, &call);
                if call.expects_ack() && ui.button(tr(de, "Acknowledge", "Bestätigen")).clicked() {
                    self.acknowledge_shore();
                }
                if ui.button(tr(de, "Dismiss", "Schließen")).clicked() {
                    self.shore_inbox = None;
                }
            });
        }
        card(ui, |ui| {
            ui.strong(tr(de, "Call the vessel", "Schiff anrufen"));
            if self.shore_form.target.is_empty() {
                self.shore_form.target = self.ship().to_owned();
            }
            if ui
                .button(tr(de, "Address this vessel", "Dieses Schiff adressieren"))
                .clicked()
            {
                self.shore_form.target = if self.shore_form.kind == CallType::Group {
                    self.settings.group.clone()
                } else {
                    self.ship().into()
                };
            }
            form(ui, &mut self.shore_form, true, &self.settings.directory);
            if ui
                .button(tr(de, "Send from shore", "Von Land senden"))
                .clicked()
            {
                match self.shore_form.call(
                    &self.settings.shore,
                    &self.settings.shore_group,
                    self.shore_fix(),
                ) {
                    Ok(call) => self.send_shore(call),
                    Err(e) => self.notice = e.into(),
                }
            }
        });
    }

    pub(crate) fn network_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(
            self.settings.german,
            "Communications hub",
            "Kommunikationszentrale",
        ));
        card(ui, |ui| {
            ui.strong(tr(de, "Vessel connection", "Verbindung des Schiffs"));
            ui.label(tr(
                de,
                "Hub hostname or IP and port",
                "Hostname oder IP-Adresse und Port der Zentrale",
            ));
            ui.add_enabled(
                self.practice.is_none(),
                egui::TextEdit::singleline(&mut self.settings.remote),
            );
            if self.link.is_some() {
                if ui.button(tr(de, "Disconnect", "Trennen")).clicked() {
                    self.link = None;
                    self.notice = "Disconnected.".into();
                }
            } else if ui
                .add_enabled(
                    self.dialing.is_none(),
                    egui::Button::new(if self.dialing.is_some() {
                        tr(de, "Connecting…", "Verbindet…")
                    } else {
                        tr(de, "Connect", "Verbinden")
                    }),
                )
                .clicked()
            {
                self.dialing = Some(Connection::dial(self.settings.remote.trim().to_owned()));
            }
        });
        card(ui, |ui| {
            ui.strong(tr(de, "Host a hub", "Zentrale betreiben"));
            if let Some(hub) = &self.hub {
                ui.label(format!(
                    "Listening on {}  ·  {} peers",
                    hub.address(),
                    hub.peers.len()
                ));
                for peer in &hub.peers {
                    ui.monospace(format!(
                        "{}    {}    {}",
                        peer.address, peer.station, peer.group
                    ));
                }
                if ui.button(tr(de, "Stop hub", "Zentrale stoppen")).clicked() {
                    self.hub = None;
                }
            } else {
                ui.label(tr(
                    de,
                    "Listen IP and port · use 0.0.0.0:9540 to accept LAN peers",
                    "Lokale IP und Port · 0.0.0.0:9540 für Verbindungen aus dem LAN",
                ));
                ui.add_enabled(
                    self.practice.is_none(),
                    egui::TextEdit::singleline(&mut self.settings.bind),
                );
                if ui.button(tr(de, "Start hub", "Zentrale starten")).clicked() {
                    match Hub::start(self.settings.bind.trim()) {
                        Ok(hub) => self.hub = Some(hub),
                        Err(e) => self.notice = e.to_string(),
                    }
                }
            }
        });
    }

    pub(crate) fn settings_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(self.settings.german, "Settings", "Einstellungen"));
        card(ui, |ui| {
            if let Some(locked) = &self.locked {
                ui.monospace(format!("Vessel MMSI  {locked}  (locked)"));
            } else {
                edit_id(
                    ui,
                    tr(de, "Vessel MMSI", "Schiffs-MMSI"),
                    &mut self.settings.ship,
                );
            }
            edit_id(
                ui,
                tr(de, "Group MMSI", "Gruppen-MMSI"),
                &mut self.settings.group,
            );
            if ui
                .small_button(tr(
                    de,
                    "Fill missing practice MMSIs",
                    "Fehlende Übungs-MMSIs einsetzen",
                ))
                .clicked()
            {
                if self.locked.is_none() && self.settings.ship.is_empty() {
                    self.settings.ship = crate::station::PRACTICE_SHIP.into();
                }
                if self.settings.group.is_empty() {
                    self.settings.group = crate::station::PRACTICE_FLEET.into();
                }
            }
            ui.checkbox(
                &mut self.settings.exam,
                tr(
                    de,
                    "Exam mode · suppress repeat distress calls",
                    "Prüfungsmodus · keine Wiederholung von Notrufen",
                ),
            );
            ui.checkbox(
                &mut self.settings.contrast,
                tr(de, "High-contrast display", "Hoher Anzeigekontrast"),
            );
            ui.add(
                egui::Slider::new(&mut self.settings.backlight, 0..=5).text(tr(
                    de,
                    "Display backlight",
                    "Displaybeleuchtung",
                )),
            );
            ui.checkbox(
                &mut self.settings.sounds,
                tr(de, "Radio audio", "Funkgerät-Ton"),
            );
            ui.checkbox(
                &mut self.settings.key_beeps,
                tr(de, "Key beeps", "Tastentöne"),
            );
            ui.checkbox(&mut self.settings.german, "Deutsch");
            if self.audio.is_none() {
                ui.label(tr(
                    de,
                    "No audio output available.",
                    "Kein Audioausgang verfügbar.",
                ));
            }
        });
        if self.practice.is_none() {
            self.settings.speech.settings_ui(ui);
        }
        if !self.reset
            && ui
                .button(tr(de, "Factory reset…", "Werkseinstellungen…"))
                .clicked()
        {
            self.reset = true;
        }
        if self.reset {
            ui.label(tr(
                de,
                "Clear saved station settings, directory and call history?",
                "Einstellungen, Verzeichnis und Rufprotokoll löschen?",
            ));
            ui.horizontal(|ui| {
                if ui
                    .button(tr(de, "Reset station", "Station zurücksetzen"))
                    .clicked()
                {
                    let locked = self.locked.clone();
                    let practice = self.practice.take();
                    *self = Station::new(Default::default(), locked, self.smoke);
                    self.practice = practice;
                    self.notice = "Factory settings restored.".into();
                }
                if ui.button(tr(de, "Cancel", "Abbrechen")).clicked() {
                    self.reset = false;
                }
            });
        }
    }

    pub(crate) fn log_view(&mut self, ui: &mut Ui) {
        let de = self.settings.german;
        ui.heading(tr(self.settings.german, "Call log", "Rufprotokoll"));
        if self.log.is_empty() {
            ui.label(tr(
                de,
                "Calls made and received during this session appear here.",
                "Hier erscheinen die Rufe dieser Sitzung.",
            ));
        }
        for entry in &self.log {
            card(ui, |ui| {
                ui.small(format!("{} UTC    {}", entry.time, entry.route));
                call_details(ui, &entry.call);
            });
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        if self.page != Page::Radio || !self.powered {
            return;
        }
        let (cancel, enter, soft, digits) = ctx.input_mut(|i| {
            let soft = [egui::Key::F1, egui::Key::F2, egui::Key::F3, egui::Key::F4]
                .into_iter()
                .position(|key| i.key_pressed(key));
            let digits: Vec<char> = i
                .events
                .iter()
                .filter_map(|event| {
                    if let egui::Event::Text(text) = event
                        && text.len() == 1
                        && text.as_bytes()[0].is_ascii_digit()
                    {
                        text.chars().next()
                    } else {
                        None
                    }
                })
                .collect();
            (
                i.key_pressed(egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                soft,
                digits,
            )
        });
        if cancel {
            self.panel_key('C');
            return;
        }
        for digit in digits {
            self.panel_key(digit);
        }
        if enter {
            self.panel_key('E');
        }
        if let Some(key) = soft {
            self.soft_key(key);
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !ctx.input(|i| i.viewport().fullscreen.unwrap_or(self.fullscreen));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }
}

fn coordinates(ui: &mut Ui, lat: &mut f64, lon: &mut f64) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Latitude °N");
        ui.add(
            egui::DragValue::new(lat)
                .range(-90.0..=90.0)
                .speed(0.01)
                .fixed_decimals(4),
        );
        ui.label("Longitude °E");
        ui.add(
            egui::DragValue::new(lon)
                .range(-180.0..=180.0)
                .speed(0.01)
                .fixed_decimals(4),
        );
    });
}

fn edit_fix(ui: &mut Ui, fix: &mut Fix, simulated_gps: (f64, f64), de: bool) {
    ui.horizontal_wrapped(|ui| {
        for (label, (lat, lon)) in [
            (
                tr(
                    de,
                    "Use current simulated GPS",
                    "Aktuelles simuliertes GPS verwenden",
                ),
                simulated_gps,
            ),
            (
                tr(de, "Use Sydney Harbour", "Sydney Harbour verwenden"),
                gps::SYDNEY_HARBOUR,
            ),
        ] {
            if ui.button(label).clicked() {
                *fix = Fix {
                    latitude: Some(lat),
                    longitude: Some(lon),
                    utc: Some(gps::now()),
                };
            }
        }
    });
    let mut lat = fix.latitude.unwrap_or(simulated_gps.0);
    let mut lon = fix.longitude.unwrap_or(simulated_gps.1);
    let mut present = fix.latitude.is_some() && fix.longitude.is_some();
    ui.checkbox(&mut present, "Position available");
    ui.add_enabled_ui(present, |ui| coordinates(ui, &mut lat, &mut lon));
    fix.latitude = present.then_some(lat);
    fix.longitude = present.then_some(lon);
    let mut time = fix.utc.clone().unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label("UTC");
        ui.add(
            egui::TextEdit::singleline(&mut time)
                .hint_text("YYYY-MM-DD HH:MM:SS")
                .char_limit(19),
        );
    });
    if ui
        .small_button(tr(de, "Set UTC to now", "Aktuelle UTC setzen"))
        .clicked()
    {
        time = gps::now();
    }
    fix.utc = (!time.is_empty()).then_some(time);
    if fix.utc.as_ref().is_some_and(|t| !gps::valid_time(t)) {
        ui.label("Use YYYY-MM-DD HH:MM:SS.");
    }
}

impl eframe::App for Station {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if !self.smoke {
            eframe::set_value(storage, "station", &self.settings);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        if self.guide.show(&ctx) && self.lesson.is_none() {
            self.start_lesson();
        }
        if let Some(lesson) = &mut self.lesson {
            lesson.tick(&ctx);
            lesson.keyboard(&ctx);
            if egui::CentralPanel::default()
                .show(ui, |ui| lesson.lesson_view(ui))
                .inner
            {
                self.lesson = None;
            }
            return;
        }
        self.keyboard(&ctx);
        let de = self.settings.german;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(16, 28, 35))
                    .inner_margin(8),
            )
            .show(ui, |ui| {
                let previous = self.page;
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button(tr(de, "File", "Datei"), |ui| {
                        self.page_item(ui, Page::Settings, tr(de, "Settings", "Einstellungen"));
                        self.page_item(ui, Page::Position, "GPS");
                        self.page_item(ui, Page::Directory, tr(de, "Directory", "Verzeichnis"));
                    });
                    ui.menu_button(tr(de, "View", "Ansicht"), |ui| {
                        self.page_item(ui, Page::Radio, tr(de, "Radio", "Funk"));
                        self.page_item(ui, Page::Log, tr(de, "Call log", "Rufprotokoll"));
                        if ui.button(tr(de, "Full screen", "Vollbild")).clicked() {
                            self.toggle_fullscreen(&ctx);
                            ui.close();
                        }
                    });
                    ui.menu_button(tr(de, "Communication", "Kommunikation"), |ui| {
                        self.page_item(ui, Page::Shore, tr(de, "Shore station", "Küstenfunk"));
                        self.page_item(ui, Page::Network, tr(de, "Network", "Netzwerk"));
                    });
                    ui.menu_button(tr(de, "Help", "Hilfe"), |ui| {
                        self.tutorial_menu(ui);
                        if ui
                            .button(tr(de, "User guide", "Benutzerhandbuch (Englisch)"))
                            .clicked()
                        {
                            self.guide.open(&ctx);
                            ui.close();
                        }
                    });
                    if self.page != Page::Radio
                        && ui
                            .button(tr(de, "Return to radio", "Zurück zum Funkgerät"))
                            .clicked()
                    {
                        self.page = Page::Radio;
                    }
                });
                if previous != self.page {
                    self.hold = None;
                }
                ui.separator();
                if !self.notice.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(MINT, &self.notice);
                        if ui.small_button("Dismiss").clicked() {
                            self.notice.clear();
                        }
                    });
                }
                if self.page != Page::Radio
                    && !self.inbox.is_empty()
                    && ui
                        .button(format!(
                            "Incoming {} call · Open radio",
                            self.inbox[0].category.label()
                        ))
                        .clicked()
                {
                    self.page = Page::Radio;
                }
                egui::ScrollArea::vertical()
                    .id_salt(self.page as u8)
                    .show(ui, |ui| match self.page {
                        Page::Radio => self.radio_view(ui),
                        Page::Position => self.position_view(ui),
                        Page::Directory => self.directory_view(ui),
                        Page::Shore => self.shore_view(ui),
                        Page::Network => self.network_view(ui),
                        Page::Log => self.log_view(ui),
                        Page::Settings => self.settings_view(ui),
                    });
            });
        if self.smoke && ctx.cumulative_frame_nr() == 2 {
            let viewport = ctx.clone();
            ctx.request_screenshot(move |image| {
                let sample = image.pixels.iter().step_by(31);
                assert!(
                    sample.clone().any(|color| color.g() > 160)
                        && sample.clone().any(|color| color.g() < 80)
                        && sample.clone().any(
                            |color| color.r() > 150 && color.r().saturating_sub(color.g()) > 65
                        ),
                    "The radio display did not render."
                );
                viewport.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
    }
}
