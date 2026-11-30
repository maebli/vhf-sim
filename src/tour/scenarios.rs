use super::{BEACON, FLEET, RMC, Step, Target, Transmission};
use crate::faceplate::PanelMode;
use crate::radio::Category;
use crate::station::{CallType, Page, PositionMode, Station};

#[derive(Clone, Copy, PartialEq)]
pub enum Scenario {
    Harbour,
    Vessel,
    ManualNumber,
    Group,
    Safety,
    Urgency,
    Incoming(CallType),
    Queue,
    AddressFilter,
    CancelRoutine,
    Distress,
    AbortDistress,
    NoFixDistress,
    RepeatDistress,
    Exam,
    Tune,
    Keypad,
    Controls,
    PowerLimit,
    InvalidChannel,
    History,
    Position,
    Import,
    BadChecksum,
    Directory,
    Identity,
    Shore,
    Network,
    Reset,
}

use Scenario::*;

pub const CATALOG: &[(&str, &[Scenario])] = &[
    ("Guided speaking", &[Harbour]),
    (
        "Radio controls",
        &[Tune, Keypad, Controls, PowerLimit, InvalidChannel],
    ),
    (
        "Send a call",
        &[Vessel, ManualNumber, Group, Safety, Urgency, CancelRoutine],
    ),
    (
        "Receive a call",
        &[
            Incoming(CallType::Individual),
            Incoming(CallType::Group),
            Incoming(CallType::Safety),
            Incoming(CallType::Urgency),
            Incoming(CallType::Distress),
            History,
            Queue,
            AddressFilter,
        ],
    ),
    (
        "Distress practice",
        &[Distress, AbortDistress, RepeatDistress, Exam, NoFixDistress],
    ),
    (
        "Station setup",
        &[Position, Import, BadChecksum, Directory, Identity, Reset],
    ),
    ("Station to station", &[Shore, Network]),
];

impl Scenario {
    pub fn title(self) -> &'static str {
        match self {
            InvalidChannel => "Reject a DSC-only channel",
            Queue => "Handle two incoming calls",
            AddressFilter => "Check group address filtering",
            NoFixDistress => "Send an undesignated alert after GPS loss",
            BadChecksum => "Correct an invalid GPS sentence",
            Harbour => "Call Harbour",
            Vessel => "Call another vessel",
            ManualNumber => "Dial a vessel by MMSI",
            Group => "Call your group",
            Safety => "Send a safety call",
            Urgency => "Send an urgency call",
            Incoming(CallType::Individual) => "Answer an individual call",
            Incoming(CallType::Group) => "Receive a group call",
            Incoming(CallType::Safety) => "Receive a safety call",
            Incoming(CallType::Urgency) => "Receive an urgency call",
            Incoming(CallType::Distress) => "Receive a distress alert",
            CancelRoutine => "Stop an unanswered call",
            Distress => "Send a distress alert",
            AbortDistress => "Cancel a distress countdown",
            RepeatDistress => "Handle a repeat distress alert",
            Exam => "Send a single alert in exam mode",
            Tune => "Tune and use dual watch",
            Keypad => "Correct a channel entry",
            Controls => "Power, sound and backlight",
            PowerLimit => "Select transmit power",
            History => "Review received calls",
            Position => "Recover from GPS loss",
            Import => "Import an NMEA position",
            Directory => "Manage a directory contact",
            Identity => "Set vessel and group identities",
            Shore => "Operate the shore station",
            Network => "Connect two vessels over TCP",
            Reset => "Reset a practice station",
        }
    }

    pub fn prepare(self, s: &mut Station) {
        match self {
            Incoming(kind) => s.practice_incoming(kind),
            Directory => {
                s.settings.directory.remove("Beacon");
            }
            Queue => {
                s.practice_incoming(CallType::Individual);
                s.practice_incoming(CallType::Urgency);
            }
            AddressFilter => {
                s.shore_form.kind = CallType::Group;
                s.shore_form.target = "023200002".into();
            }
            BadChecksum => s.nmea = RMC.replace("*6A", "*00"),
            History => {
                for kind in [CallType::Individual, CallType::Safety] {
                    s.practice_incoming(kind);
                    s.accept();
                }
            }
            Controls => {
                s.settings.squelch = 0.2;
                s.power();
            }
            ManualNumber => s.settings.directory.clear(),
            Identity => {
                s.settings.ship.clear();
                s.settings.group.clear();
            }
            Import => s.nmea = RMC.into(),
            Network => {
                s.settings.bind = "127.0.0.1:0".into();
                s.settings.remote.clear();
            }
            _ => (),
        }
    }

    pub fn steps(self) -> Vec<Step> {
        use Step::*;
        use Target::{Cancel, Cover, Digit, Lamp, Power, Sixteen, Soft, Squelch, Watch, Watts};
        let receive = |kind| {
            vec![
                panel(
                    Soft(1),
                    "Read the incoming call. Press Stop to silence its alarm. The call stays on screen.",
                    |s| {
                        s.practice
                            .as_ref()
                            .is_some_and(|p| p.last_key == Some(Soft(1)))
                            && !s.inbox.is_empty()
                    },
                ),
                if kind == CallType::Individual {
                    panel(
                        Soft(0),
                        "Press Ack to reply to Harbour and tune to channel 72.",
                        |s| {
                            s.inbox.is_empty()
                                && s.channel == 72
                                && s.log.front().is_some_and(|e| {
                                    e.route == "TX" && e.call.category == Category::Ack
                                })
                        },
                    )
                } else {
                    panel(
                        Soft(0),
                        "Read the proposed channel. Press OK to accept the call and tune.",
                        |s| {
                            s.inbox.is_empty()
                                && s.practice
                                    .as_ref()
                                    .is_some_and(|p| p.last_key == Some(Soft(0)))
                                && s.received_log
                                    .front()
                                    .is_some_and(|c| c.channel == s.channel)
                        },
                    )
                },
            ]
        };
        match self {
            Harbour => vec![Send(Transmission::Harbour), Reply, CallHarbourByVoice],
            Vessel => vec![Send(Transmission::Beacon), Reply],
            ManualNumber => vec![Send(Transmission::Keypad), Reply],
            Group => vec![Send(Transmission::Group)],
            Safety => vec![Send(Transmission::Safety)],
            Urgency => vec![Send(Transmission::Urgency)],
            Incoming(kind) => receive(kind),
            InvalidChannel => vec![RejectChannel70, Channel(72)],
            Queue => vec![
                panel(
                    Soft(0),
                    "Two calls are waiting. Press Ack to answer the first individual call.",
                    |s| {
                        s.channel == 72
                            && s.inbox
                                .front()
                                .is_some_and(|c| c.category == Category::Urgency)
                    },
                ),
                panel(
                    Soft(0),
                    "Read the next call. Press OK to tune to 16 for the urgency broadcast.",
                    |s| s.channel == 16 && s.inbox.is_empty(),
                ),
            ],
            AddressFilter => vec![
                page(
                    Page::Shore,
                    "Send the prepared group call to 023200002. Your vessel belongs to group 023200001.",
                    |s| {
                        s.inbox.is_empty()
                            && s.log.front().is_some_and(|e| {
                                e.route == "Shore TX" && e.call.destination.label() == "023200002"
                            })
                    },
                ),
                page(
                    Page::Shore,
                    "Click Address this vessel. Send the group call again.",
                    |s| {
                        s.inbox
                            .front()
                            .is_some_and(|c| c.destination.label() == FLEET)
                    },
                ),
                panel(
                    Soft(0),
                    "The matching group call reached the radio. Press OK to accept it.",
                    |s| s.channel == 6 && s.inbox.is_empty(),
                ),
            ],
            NoFixDistress => vec![
                page(
                    Page::Position,
                    "Select Signal lost before preparing the alert.",
                    |s| s.settings.mode == PositionMode::Lost,
                ),
                panel(
                    Cover,
                    "Open the black DISTRESS cover. Leave the nature as Undesignated.",
                    distress_draft,
                ),
                panel(
                    Target::Distress,
                    "Hold DIST for five seconds. This alert will carry no GPS fix.",
                    |s| {
                        s.waiting.as_ref().is_some_and(|(c, _)| {
                            c.category == Category::Distress
                                && c.nature == 0
                                && c.fix.latitude.is_none()
                                && c.fix.longitude.is_none()
                                && c.fix.utc.is_none()
                        })
                    },
                ),
                Reply,
            ],
            BadChecksum => vec![
                page(
                    Page::Position,
                    "Open Import NMEA RMC fix and apply the supplied sentence. Read the checksum error.",
                    |s| s.notice == "Invalid NMEA checksum.",
                ),
                page(
                    Page::Position,
                    "Change the checksum after the asterisk from 00 to 6A. Apply the corrected sentence.",
                    |s| {
                        s.settings.mode == PositionMode::Manual
                            && s.fix().utc.as_deref() == Some("1994-03-23 12:35:19")
                    },
                ),
            ],
            CancelRoutine => vec![Send(Transmission::Beacon), stop_waiting()],
            Distress => vec![Send(Transmission::Distress), Reply],
            AbortDistress => vec![
                panel(
                    Cover,
                    "Open the black DISTRESS cover on the practice radio.",
                    distress_draft,
                ),
                panel(
                    Target::Distress,
                    "Press and hold DIST until the countdown starts. Release before five seconds.",
                    |s| s.hold.is_some(),
                ),
                panel(
                    Target::Distress,
                    "Release DIST now. The countdown returns to five.",
                    |s| distress_draft(s) && s.hold.is_none() && s.log.is_empty(),
                ),
                panel(Soft(0), "Press Back to close the cover.", |s| {
                    s.compose.is_none() && s.log.is_empty()
                }),
            ],
            RepeatDistress => vec![
                Send(Transmission::Distress),
                Clock,
                Read(Page::Log, "Find the original TX and the later Repeat TX."),
                stop_waiting(),
            ],
            Exam => vec![
                page(
                    Page::Settings,
                    "Enable Exam mode to suppress repeat distress calls.",
                    |s| s.settings.exam,
                ),
                Send(Transmission::Distress),
                Clock,
                Read(
                    Page::Log,
                    "Check the log. Exam mode kept the alert to one outgoing transmission.",
                ),
                Reply,
            ],
            Tune => vec![
                Channel(72),
                panel(
                    Watch,
                    "Press D/W. Watch the display alternate between 72 and 16.",
                    |s| s.dual.is_some_and(|t| t.elapsed().as_millis() >= 1300),
                ),
                panel(Watch, "Press D/W again to keep listening on 72.", |s| {
                    s.dual.is_none() && s.channel == 72
                }),
                panel(
                    Sixteen,
                    "Press the red 16 button to return to channel 16.",
                    |s| s.channel == 16,
                ),
            ],
            Keypad => vec![
                panel(Digit(7), "Enter the first digit, 7.", |s| s.digits == "7"),
                panel(Cancel, "Press C to clear the unfinished entry.", |s| {
                    s.digits.is_empty()
                        && s.practice
                            .as_ref()
                            .is_some_and(|p| p.last_key == Some(Cancel))
                }),
                Channel(72),
            ],
            Controls => vec![
                panel(Power, "Turn VOL up to power the radio.", |s| s.powered),
                panel(Power, "Raise VOL to at least halfway.", |s| {
                    s.settings.volume >= 0.5
                }),
                panel(
                    Squelch,
                    "Raise SQ past halfway to suppress simulated background noise.",
                    |s| s.settings.squelch >= 0.5,
                ),
                panel(
                    Lamp,
                    "Press the lamp button to change the backlight.",
                    |s| s.settings.backlight != 5,
                ),
                panel(Power, "Turn VOL fully down to switch the radio off.", |s| {
                    !s.powered
                }),
            ],
            PowerLimit => vec![
                Channel(72),
                panel(Watts, "Press 1/25 to select low power. Look for Lo.", |s| {
                    s.watts == 1
                }),
                panel(Watts, "Press 1/25 again. Look for Hi.", |s| s.watts == 25),
                Channel(17),
                panel(
                    Sixteen,
                    "Channel 17 selected low power automatically. Press 16 and check for Hi.",
                    |s| s.channel == 16 && s.watts == 25,
                ),
            ],
            History => vec![
                panel(Soft(0), "Two calls are stored. Press DSC.", |s| {
                    s.panel_mode == PanelMode::Dsc
                }),
                panel(Soft(2), "Press Log to read the newest call.", |s| {
                    s.panel_mode == PanelMode::Log(0)
                }),
                panel(Soft(1), "Press Back to read the older routine call.", |s| {
                    s.panel_mode == PanelMode::Log(1)
                }),
                panel(
                    Soft(2),
                    "Press Next to return to the newer safety call.",
                    |s| s.panel_mode == PanelMode::Log(0),
                ),
                Read(
                    Page::Log,
                    "Find the routine call, its outgoing acknowledgement, and the later safety call in the session log.",
                ),
            ],
            Position => vec![
                page(
                    Page::Position,
                    "Select Signal lost. Check that the position disappears.",
                    |s| s.settings.mode == PositionMode::Lost,
                ),
                page(
                    Page::Position,
                    "Select Manual fix and enable Position available.",
                    |s| s.settings.mode == PositionMode::Manual && s.fix().latitude.is_some(),
                ),
                page(
                    Page::Position,
                    "Select Use Sydney Harbour, or enter latitude 50.5 and longitude −1.5.",
                    |s| {
                        let fix = &s.settings.manual;
                        s.settings.mode == PositionMode::Manual
                            && fix.latitude.zip(fix.longitude).is_some_and(|point| {
                                point == (50.5, -1.5) || point == crate::gps::SYDNEY_HARBOUR
                            })
                    },
                ),
                page(
                    Page::Position,
                    "Select GPS simulator to restore the GPS fix.",
                    |s| s.settings.mode == PositionMode::Gps,
                ),
            ],
            Import => vec![
                page(
                    Page::Position,
                    "Expand Import NMEA RMC fix. Apply the supplied sentence or fill a sample from the simulated GPS and apply it.",
                    |s| s.settings.mode == PositionMode::Manual && s.notice == "GPS input applied.",
                ),
                Read(
                    Page::Position,
                    "Read the imported position and UTC under Manual fix.",
                ),
            ],
            Directory => vec![
                page(
                    Page::Directory,
                    "Save a station named Pilot with MMSI 232123457.",
                    |s| {
                        s.settings
                            .directory
                            .get("Pilot")
                            .is_some_and(|id| id == BEACON)
                    },
                ),
                page(
                    Page::Directory,
                    "Click Edit beside Pilot. Rename it Pilot boat and save.",
                    |s| {
                        !s.settings.directory.contains_key("Pilot")
                            && s.settings
                                .directory
                                .get("Pilot boat")
                                .is_some_and(|id| id == BEACON)
                    },
                ),
                page(
                    Page::Directory,
                    "Click Call beside Pilot boat to open an addressed draft.",
                    |s| {
                        s.page == Page::Radio
                            && s.compose.as_ref().is_some_and(|f| f.target == BEACON)
                    },
                ),
                panel(
                    Cancel,
                    "Check the MMSI or saved name. Press C to discard the draft.",
                    |s| s.compose.is_none(),
                ),
                page(
                    Page::Directory,
                    "Remove Pilot boat from the practice directory.",
                    |s| !s.settings.directory.contains_key("Pilot boat"),
                ),
            ],
            Identity => vec![
                page(Page::Settings, "Enter 232123456 as the vessel MMSI.", |s| {
                    s.ship() == super::SHIP
                }),
                page(Page::Settings, "Enter 023200001 as the group MMSI.", |s| {
                    s.settings.group == FLEET
                }),
                Send(Transmission::Group),
            ],
            Shore => vec![
                Send(Transmission::Harbour),
                page(
                    Page::Shore,
                    "You are now Harbour. Check the vessel MMSI and click Acknowledge to assign channel 24.",
                    |s| s.channel == 24 && s.waiting.is_none(),
                ),
                page(
                    Page::Shore,
                    "Address this vessel, select CH 72, then Send from shore.",
                    |s| {
                        s.inbox.front().is_some_and(|c| {
                            c.category == Category::Routine && c.channel == 72 && c.expects_ack()
                        })
                    },
                ),
                panel(
                    Soft(0),
                    "Back on the vessel, press Ack to accept channel 72.",
                    |s| s.inbox.is_empty() && s.channel == 72,
                ),
                Read(
                    Page::Log,
                    "Find the two calls and their acknowledgements. TX and RX are relative to the vessel.",
                ),
            ],
            Network => vec![
                page(
                    Page::Network,
                    "Start the practice hub on this computer. It will choose a free port.",
                    |s| s.hub.is_some(),
                ),
                page(
                    Page::Network,
                    "Click Connect to join the hub. Wait for both practice vessel MMSIs to appear.",
                    |s| {
                        s.link.is_some()
                            && s.hub.as_ref().is_some_and(|h| {
                                [super::SHIP, BEACON]
                                    .iter()
                                    .all(|id| h.peers.iter().any(|p| p.station == *id))
                            })
                    },
                ),
                Send(Transmission::Beacon),
                Reply,
                page(
                    Page::Network,
                    "Disconnect your vessel after Beacon acknowledges on channel 72.",
                    |s| s.link.is_none(),
                ),
                page(Page::Network, "Stop the practice hub.", |s| s.hub.is_none()),
            ],
            Reset => vec![
                page(
                    Page::Settings,
                    "Select Factory reset, then Cancel to keep the practice profile.",
                    |s| s.reset,
                ),
                page(
                    Page::Settings,
                    "Click Cancel. The station keeps its MMSI.",
                    |s| !s.reset && s.ship() == super::SHIP,
                ),
                page(
                    Page::Settings,
                    "Select Factory reset again and confirm Reset station.",
                    |s| s.ship().is_empty() && s.settings.directory.is_empty(),
                ),
            ],
        }
    }

    pub fn result(self) -> &'static str {
        match self {
            InvalidChannel => "The radio rejected channel 70 and accepted voice channel 72.",
            Queue => "You handled both calls in order and tuned to channel 16.",
            AddressFilter => "Only the call addressed to your vessel’s group reached its inbox.",
            NoFixDistress => {
                "Harbour acknowledged the undesignated alert sent without position or UTC."
            }
            BadChecksum => "The GPS receiver accepted the corrected sentence.",
            Harbour => "Harbour acknowledged. The working channel is 24.",
            Vessel | ManualNumber => "Beacon acknowledged. Both vessels use channel 72.",
            Group | Identity => {
                "The routine group call specified channel 72 for the follow-up conversation."
            }
            Safety => "The all-stations safety call specified channel 72.",
            Urgency => "The all-stations urgency call specified channel 16.",
            Incoming(CallType::Individual) => "You acknowledged Harbour and tuned to channel 72.",
            Incoming(_) => "You accepted the incoming broadcast and tuned to its channel.",
            Distress | Exam => {
                "Harbour acknowledged the practice alert. The radio is on channel 16."
            }
            AbortDistress => "You released the button in time. The transmit log is empty.",
            RepeatDistress => "The log recorded one repeat. You stopped the pending alert.",
            CancelRoutine => "The radio stopped waiting for a reply.",
            Tune | PowerLimit => "The radio is back on channel 16 at high power.",
            Keypad => "You cleared the unfinished entry and tuned to channel 72.",
            Controls => "The practice radio is off.",
            Position => "The radio is using the simulated GPS fix again.",
            Import => "The imported RMC sentence supplied the position and UTC.",
            Directory => "You saved, renamed, called, and removed the practice contact.",
            History | Shore => "You reviewed the calls and their directions in the station log.",
            Network => "The vessels exchanged a call over TCP. The practice hub is closed.",
            Reset => "The practice station has its factory settings.",
        }
    }
}

fn distress_draft(s: &Station) -> bool {
    s.compose
        .as_ref()
        .is_some_and(|f| f.kind == CallType::Distress)
}

fn stop_waiting() -> Step {
    panel(
        Target::Soft(3),
        "Press Stop to end the wait for acknowledgement.",
        |s| s.waiting.is_none(),
    )
}

fn panel(target: Target, text: &'static str, met: fn(&Station) -> bool) -> Step {
    Step::Check {
        page: Page::Radio,
        target: Some(target),
        text,
        met,
    }
}

fn page(page: Page, text: &'static str, met: fn(&Station) -> bool) -> Step {
    Step::Check {
        page,
        target: None,
        text,
        met,
    }
}
