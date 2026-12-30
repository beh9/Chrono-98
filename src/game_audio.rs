//! Embedded recordings. Both themes can use either collection.
use crate::model::{ClickKind, Corporation, CyberSound, GameSound, TickSound};

pub const RUTHLESS_CLICK: &[u8] = include_bytes!("../assets/ruthless/audio/mouse_up.wav");

macro_rules! cyber_clip {
    ($name:literal) => {
        include_bytes!(concat!("../assets/cyberpunk/audio/", $name, ".flac"))
    };
}

pub fn cyber_click(kind: ClickKind) -> &'static [u8] {
    match kind {
        ClickKind::Select => cyber_clip!("select"),
        ClickKind::Confirm => cyber_clip!("confirm"),
        ClickKind::Back => cyber_clip!("back"),
    }
}

pub fn cyberpunk(sound: CyberSound) -> &'static [u8] {
    match sound {
        CyberSound::IncomingCall => cyber_clip!("incoming_call"),
        CyberSound::NewMessage => cyber_clip!("new_message"),
        CyberSound::Elevator => cyber_clip!("elevator"),
        CyberSound::HackComplete => cyber_clip!("hack_complete"),
        CyberSound::NewQuest => cyber_clip!("new_quest"),
        CyberSound::QuestComplete => cyber_clip!("quest_complete"),
    }
}

macro_rules! ruthless_clip {
    ($name:literal) => {
        include_bytes!(concat!("../assets/ruthless/audio/", $name, ".flac"))
    };
}

/// A one- or two-second cycle, with a strike at the start of each second.
pub fn ticking(sound: TickSound) -> Option<&'static [u8]> {
    Some(match sound {
        TickSound::Off => return None,
        TickSound::WallClock => cyber_clip!("tick_wall"),
        TickSound::Circuit => cyber_clip!("tick_circuit"),
        TickSound::Pulse => cyber_clip!("tick_pulse"),
        TickSound::Clockwork => ruthless_clip!("tick_clockwork"),
        TickSound::Techno => ruthless_clip!("tick_techno"),
        TickSound::Brass => ruthless_clip!("tick_brass"),
    })
}

pub fn ruthless(sound: GameSound) -> &'static [u8] {
    use Corporation::*;
    use GameSound::*;
    match sound {
        Signature(Clockwork) => ruthless_clip!("clocks"),
        Warning(Clockwork) => ruthless_clip!("clocks_bad"),
        Signature(Techno) => ruthless_clip!("techno"),
        Warning(Techno) => ruthless_clip!("techno_bad"),
        Signature(Fire) => ruthless_clip!("fire"),
        Warning(Fire) => ruthless_clip!("fire_bad"),
        Signature(Organic) => ruthless_clip!("organic"),
        Warning(Organic) => ruthless_clip!("organic_bad"),
        Signature(Medieval) => ruthless_clip!("medieval"),
        Warning(Medieval) => ruthless_clip!("medieval_bad"),
        Signature(Industry) => ruthless_clip!("heavy"),
        Warning(Industry) => ruthless_clip!("heavy_bad"),
        Signature(Evil) => ruthless_clip!("evil"),
        Warning(Evil) => ruthless_clip!("evil_bad"),
        Signature(Startup) => ruthless_clip!("startup"),
        Warning(Startup) => ruthless_clip!("startup_bad"),
        Title => ruthless_clip!("ruthless"),
    }
}
