use crate::gps::{self, Fix};
use crate::radio::{self, Call, Category, Destination};

pub const SIZE: usize = 89;
pub type Frame = [u8; SIZE];

pub enum Message {
    Presence(String, String),
    Call(Call),
}

fn put_number(frame: &mut Frame, at: usize, value: u16) {
    frame[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

fn put_text(field: &mut [u8], text: &str) {
    let count = text.len().min(field.len() - 1);
    field[..count].copy_from_slice(&text.as_bytes()[..count]);
}

impl Message {
    pub fn encode(&self) -> Frame {
        let mut frame = [0; SIZE];
        let (sender, group) = match self {
            Self::Presence(sender, group) => {
                put_number(&mut frame, 0, 1);
                (sender, group)
            }
            Self::Call(call) => {
                if let Some(lat) = call.fix.latitude {
                    put_number(&mut frame, 2, 1);
                    put_text(&mut frame[8..17], &gps::coordinate(lat, true));
                }
                if let Some(lon) = call.fix.longitude {
                    put_number(&mut frame, 4, 1);
                    put_text(&mut frame[17..27], &gps::coordinate(lon, false));
                }
                if let Some(time) = &call.fix.utc {
                    put_number(&mut frame, 6, 1);
                    put_text(&mut frame[27..47], time);
                }
                put_number(&mut frame, 67, 70);
                put_number(&mut frame, 69, call.channel);
                put_number(&mut frame, 71, 25);
                put_number(
                    &mut frame,
                    73,
                    match call.category {
                        Category::Routine => 1,
                        Category::Safety => 2,
                        Category::Urgency => 3,
                        Category::Distress => 4,
                        Category::Ack => 0x1000,
                    },
                );
                let receiver = match &call.destination {
                    Destination::All => 1,
                    Destination::Group(id) => {
                        put_text(&mut frame[79..89], id);
                        2
                    }
                    Destination::Station(id) => {
                        put_text(&mut frame[79..89], id);
                        3
                    }
                };
                put_number(&mut frame, 75, receiver);
                put_number(&mut frame, 77, call.nature as u16);
                (&call.sender, &call.group)
            }
        };
        put_text(&mut frame[47..57], sender);
        put_text(&mut frame[57..67], group);
        frame
    }

    pub fn decode(frame: &Frame) -> Option<Self> {
        let number = |at: usize| u16::from_be_bytes([frame[at], frame[at + 1]]);
        let text = |range: std::ops::Range<usize>| {
            let bytes = &frame[range];
            let end = bytes.iter().position(|b| *b == 0)?;
            std::str::from_utf8(&bytes[..end]).ok()
        };
        let sender = text(47..57)?.to_owned();
        let group = text(57..67)?.to_owned();
        if !group.is_empty() && !radio::identity(&group) {
            return None;
        }
        if number(0) == 1 && (sender.is_empty() || radio::identity(&sender)) {
            return Some(Self::Presence(sender, group));
        }
        if number(0) != 0 || !radio::identity(&sender) || number(67) != 70 {
            return None;
        }
        let category = match number(73) {
            1 => Category::Routine,
            2 => Category::Safety,
            3 => Category::Urgency,
            4 => Category::Distress,
            0x1000 => Category::Ack,
            _ => return None,
        };
        let receiver = text(79..89)?;
        let destination = match number(75) {
            1 => Destination::All,
            2 if radio::group(receiver) => Destination::Group(receiver.into()),
            3 if radio::identity(receiver) => Destination::Station(receiver.into()),
            _ => return None,
        };
        let channel = number(69);
        let nature = usize::from(number(77));
        if !radio::voice_channel(channel) || nature >= radio::NATURES.len() {
            return None;
        }
        let latitude = if number(2) == 1 {
            Some(gps::parse_coordinate(text(8..17)?, true)?)
        } else {
            None
        };
        let longitude = if number(4) == 1 {
            Some(gps::parse_coordinate(text(17..27)?, false)?)
        } else {
            None
        };
        let utc = if number(6) == 1 {
            Some(text(27..47)?)
                .filter(|s| gps::valid_time(s))
                .map(str::to_owned)
        } else {
            None
        };
        Some(Self::Call(Call {
            sender,
            group,
            category,
            destination,
            channel,
            nature,
            fix: Fix {
                latitude,
                longitude,
                utc,
            },
        }))
    }
}
