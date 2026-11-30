use crate::gps::Fix;

pub const INTERSHIP: &[u16] = &[6, 8, 9, 10, 12, 13, 15, 16, 17, 67, 69, 72, 73, 77];
pub const NATURES: &[&str] = &[
    "Undesignated",
    "Abandoning ship",
    "Piracy",
    "Person overboard",
    "Fire",
    "Flooding",
    "Collision",
    "Grounding",
    "Listing",
    "Sinking",
    "Adrift",
];

pub fn voice_channel(channel: u16) -> bool {
    matches!(channel, 1..=28 | 60..=69 | 71..=88)
}

pub fn low_power(channel: u16) -> bool {
    matches!(channel, 15 | 17 | 75 | 76)
}

pub fn identity(value: &str) -> bool {
    value.len() == 9 && value.bytes().all(|digit| digit.is_ascii_digit())
}

pub fn group(value: &str) -> bool {
    identity(value) && value.starts_with('0') && !value.starts_with("00")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Routine,
    Safety,
    Urgency,
    Distress,
    Ack,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Routine => "Routine",
            Self::Safety => "Safety",
            Self::Urgency => "Urgency",
            Self::Distress => "Distress",
            Self::Ack => "Acknowledgement",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    All,
    Group(String),
    Station(String),
}

impl Destination {
    pub fn label(&self) -> &str {
        match self {
            Self::All => "All stations",
            Self::Group(id) | Self::Station(id) => id,
        }
    }

    pub fn matches(&self, ship: &str, fleet: &str) -> bool {
        match self {
            Self::All => true,
            Self::Station(id) => id == ship,
            Self::Group(id) => id == fleet,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub sender: String,
    pub group: String,
    pub category: Category,
    pub destination: Destination,
    pub channel: u16,
    pub nature: usize,
    pub fix: Fix,
}

impl Call {
    pub fn expects_ack(&self) -> bool {
        self.category == Category::Distress
            || (self.category == Category::Routine
                && matches!(self.destination, Destination::Station(_)))
    }

    pub fn accepts_ack(&self, reply: &Call) -> bool {
        reply.category == Category::Ack
            && match &self.destination {
                Destination::Station(id) => {
                    reply.sender == *id
                        && reply.destination == Destination::Station(self.sender.clone())
                }
                Destination::All => {
                    self.category == Category::Distress
                        && match &reply.destination {
                            Destination::Station(id) => id == &self.sender,
                            Destination::All => reply.channel == 16,
                            Destination::Group(_) => false,
                        }
                }
                Destination::Group(_) => false,
            }
    }

    pub fn acknowledgement(&self, sender: &str, fleet: &str, fix: Fix, channel: u16) -> Self {
        Self {
            sender: sender.into(),
            group: fleet.into(),
            category: Category::Ack,
            destination: Destination::Station(self.sender.clone()),
            channel,
            nature: 0,
            fix,
        }
    }
}
