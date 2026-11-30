use crate::gps::{self, Fix};
use crate::radio;
use crate::station::{PositionMode, Settings};
use std::{collections::BTreeMap, env, fs, path::PathBuf};

pub fn previous_settings() -> Option<Settings> {
    let base = if cfg!(target_os = "windows") {
        env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Preferences"))
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
    }?;
    let filename = base.join("vhf-sim/vhf.conf");
    let input = fs::read_to_string(filename).ok()?;
    Some(parse(&input))
}

pub fn parse(input: &str) -> Settings {
    let mut section = "";
    let mut values = BTreeMap::new();
    for line in input.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name;
        } else if let Some((key, value)) = line.split_once('=') {
            values.insert((section, key.trim()), value.trim().trim_matches('"'));
        }
    }
    let get = |section, key| values.get(&(section, key)).copied().unwrap_or_default();
    let fix = |section| Fix {
        latitude: gps::parse_coordinate(get(section, "lat"), true),
        longitude: gps::parse_coordinate(get(section, "lon"), false),
        utc: Some(get(section, "time"))
            .filter(|t| gps::valid_time(t))
            .map(str::to_owned),
    };
    let manual = fix("vhf");
    let gps = fix("gps");
    let defaults = Settings::default();
    let mut result = Settings {
        ship: get("vhf", "mmsi").to_owned(),
        group: get("vhf", "group").to_owned(),
        shore_group: get("cc", "group").to_owned(),
        mode: if manual.latitude.is_some() && manual.longitude.is_some() {
            PositionMode::Manual
        } else {
            PositionMode::Gps
        },
        manual,
        gps_lat: gps.latitude.unwrap_or(defaults.gps_lat),
        gps_lon: gps.longitude.unwrap_or(defaults.gps_lon),
        gps_time: gps.utc.unwrap_or_default(),
        shore_fix: fix("cc"),
        exam: get("global", "exam_mode") == "true",
        german: get("global", "lang").starts_with("de"),
        monitor_all: get("cc", "all_msg") == "true",
        ..defaults
    };
    if !radio::identity(&result.ship) || result.ship.starts_with('0') {
        result.ship.clear();
    }
    if !radio::group(&result.group) {
        result.group.clear();
    }
    if !radio::group(&result.shore_group) {
        result.shore_group.clear();
    }
    if radio::identity(get("cc", "mmsi")) && get("cc", "mmsi") != "000000000" {
        result.shore = get("cc", "mmsi").into();
    }
    let host = get("com", "host");
    if !host.is_empty()
        && let Ok(port) = get("com", "port").parse::<u16>()
    {
        result.remote = if host.parse::<std::net::Ipv6Addr>().is_ok() {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        };
    }
    for ((section, key), name) in &values {
        if *section == "dir"
            && let Some(prefix) = key.strip_suffix(r"\name")
            && let Some(id) = values.get(&("dir", format!(r"{prefix}\mmsi").as_str()))
            && !name.is_empty()
            && radio::identity(id)
        {
            result.directory.insert((*name).into(), (*id).into());
        }
    }
    result
}
