use time::{OffsetDateTime, PrimitiveDateTime, macros::format_description};

const UTC_FORMAT: &[time::format_description::BorrowedFormatItem<'_>] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
use serde::{Deserialize, Serialize};

pub const SYDNEY_HARBOUR: (f64, f64) = (-33.8500, 151.2200);

pub fn sample_rmc(latitude: f64, longitude: f64) -> String {
    let now = OffsetDateTime::now_utc();
    let field = |degrees: f64, width: usize| {
        let minutes = (degrees.abs() * 60_000.0).round() as u32;
        format!(
            "{:0width$}{:02}.{:03}",
            minutes / 60_000,
            minutes / 1000 % 60,
            minutes % 1000
        )
    };
    let body = format!(
        "GPRMC,{:02}{:02}{:02},A,{},{},{},{},0.0,,{:02}{:02}{:02},,,A",
        now.hour(),
        now.minute(),
        now.second(),
        field(latitude, 2),
        if latitude < 0.0 { "S" } else { "N" },
        field(longitude, 3),
        if longitude < 0.0 { "W" } else { "E" },
        now.day(),
        u8::from(now.month()),
        now.year() % 100,
    );
    let checksum = body.bytes().fold(0, |sum, byte| sum ^ byte);
    format!("${body}*{checksum:02X}")
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fix {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub utc: Option<String>,
}

pub fn now() -> String {
    OffsetDateTime::now_utc()
        .format(UTC_FORMAT)
        .expect("fixed UTC format")
}

pub fn coordinate(value: f64, latitude: bool) -> String {
    let width = if latitude { 2 } else { 3 };
    let hemisphere = match (latitude, value.is_sign_negative()) {
        (true, false) => 'N',
        (true, true) => 'S',
        (false, false) => 'E',
        (false, true) => 'W',
    };
    let minutes = (value.abs() * 60.0).round() as u32;
    format!("{:0width$}-{:02}{hemisphere}", minutes / 60, minutes % 60)
}

pub fn parse_coordinate(value: &str, latitude: bool) -> Option<f64> {
    let (body, side) = value.split_at_checked(value.len().checked_sub(1)?)?;
    let (degrees, minutes) = body.split_once('-')?;
    let sign = match (latitude, side) {
        (true, "N") | (false, "E") => 1.0,
        (true, "S") | (false, "W") => -1.0,
        _ => return None,
    };
    from_minutes(degrees.parse().ok()?, minutes.parse().ok()?, sign, latitude)
}

fn from_minutes(degrees: u16, minutes: f64, sign: f64, latitude: bool) -> Option<f64> {
    let limit = if latitude { 90.0 } else { 180.0 };
    let result = f64::from(degrees) + minutes / 60.0;
    ((0.0..60.0).contains(&minutes) && result <= limit).then_some(result * sign)
}

pub fn valid_time(text: &str) -> bool {
    text.len() == 19 && PrimitiveDateTime::parse(text, UTC_FORMAT).is_ok()
}

pub fn rmc(sentence: &str) -> Result<Fix, &'static str> {
    let (body, checksum) = sentence
        .trim()
        .strip_prefix('$')
        .and_then(|s| s.split_once('*'))
        .ok_or("Expected an RMC sentence with a checksum.")?;
    if !body.is_ascii()
        || checksum.len() != 2
        || u8::from_str_radix(checksum, 16).ok() != Some(body.bytes().fold(0, |acc, b| acc ^ b))
    {
        return Err("Invalid NMEA checksum.");
    }
    let fields: Vec<_> = body.split(',').collect();
    if fields.len() < 10 || fields[0].len() != 5 || !fields[0].ends_with("RMC") {
        return Err("Expected an RMC sentence.");
    }
    if fields[2] == "V" {
        return Ok(Fix::default());
    }
    if fields[2] != "A" {
        return Err("Invalid GPS fix status.");
    }
    let parse = |raw: &str, side: &str, latitude| {
        let whole = raw.split('.').next()?;
        if whole.len() < 3 || whole.len() > if latitude { 4 } else { 5 } {
            return None;
        }
        let (degrees, minutes) = raw.split_at_checked(whole.len() - 2)?;
        parse_coordinate(&format!("{degrees}-{minutes}{side}"), latitude)
    };
    let (clock, fraction) = fields[1].split_once('.').unwrap_or((fields[1], ""));
    let date = fields[9];
    if clock.len() != 6
        || date.len() != 6
        || !clock
            .bytes()
            .chain(date.bytes())
            .chain(fraction.bytes())
            .all(|n| n.is_ascii_digit())
    {
        return Err("Invalid GPS date or time.");
    }
    let century = if &date[4..] >= "80" { "19" } else { "20" };
    let utc = format!(
        "{century}{}-{}-{} {}:{}:{}",
        &date[4..],
        &date[2..4],
        &date[..2],
        &clock[..2],
        &clock[2..4],
        &clock[4..]
    );
    if !valid_time(&utc) {
        return Err("Invalid GPS date or time.");
    }
    Ok(Fix {
        latitude: Some(parse(fields[3], fields[4], true).ok_or("Invalid latitude.")?),
        longitude: Some(parse(fields[5], fields[6], false).ok_or("Invalid longitude.")?),
        utc: Some(utc),
    })
}
