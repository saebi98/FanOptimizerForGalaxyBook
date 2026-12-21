//! English-only UI label helpers for Fan Optimizer For Galaxy Book.

pub fn profile_texts(id: &str) -> (&'static str, &'static str, &'static str) {
    match id {
        "ultra_quiet" => (
            "Ultra Quiet (Light)",
            "Web · Docs · Video Playback",
            "Turbo OFF, Passive cool, E-cores only, 1.8GHz cap, EPP 90",
        ),
        "quiet" => (
            "Quiet (Daily & Code)",
            "IDE · Multitasking · Calls",
            "Turbo OFF, Passive cool, Prefer E-cores, 2.2GHz cap, EPP 75",
        ),
        "balanced" => (
            "Balanced (Default)",
            "Everyday · Auto Boost",
            "Efficient Turbo Boost and automatic core scheduling",
        ),
        "performance" => (
            "Performance (Heavy)",
            "Builds · Rendering · AI · Gaming",
            "Aggressive Turbo Boost, Prefer P-cores, uncapped clocks",
        ),
        _ => ("Custom Mode", "Your Preset · Quick Edit", ""),
    }
}

pub fn overlay_label(guid: &str) -> &'static str {
    match guid {
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => "Best Power Efficiency",
        "ded574b5-45a0-4f42-8737-46345c09c238" => "Best Performance",
        _ => "Balanced",
    }
}

pub fn boost_label(code: u32) -> &'static str {
    match code {
        0 => "[0] Disabled (Lowest Noise)",
        1 => "[1] Enabled",
        2 => "[2] Aggressive",
        3 => "[3] Efficient Enabled",
        4 => "[4] Efficient Aggressive",
        5 => "[5] Aggressive At Guaranteed",
        6 => "[6] Efficient Aggressive At Guaranteed",
        _ => "Other",
    }
}

pub fn boost_short(code: u32) -> &'static str {
    match code {
        0 => "OFF",
        1 => "ON",
        2 => "Aggressive",
        3 => "Efficient",
        _ => "Active",
    }
}

pub fn cooling_label(code: u32) -> &'static str {
    match code {
        0 => "Passive (Throttle CPU before fan)",
        _ => "Active (Ramp fan before throttling)",
    }
}

pub fn cooling_short(code: u32) -> &'static str {
    match code {
        0 => "Passive",
        _ => "Active",
    }
}

pub fn sched_label(code: u32) -> &'static str {
    match code {
        0 => "All Processors",
        1 => "Performant Cores Only",
        2 => "Prefer Performant Cores",
        3 => "Efficient Cores Only (Coolest)",
        4 => "Prefer Efficient Cores (Quiet)",
        _ => "Automatic (Windows Default)",
    }
}

pub fn samsung_mode_label(raw: &str) -> String {
    match raw {
        "1" => "Quiet".to_string(),
        "2" => "Optimized".to_string(),
        "3" => "Silent".to_string(),
        "6" => "High Performance".to_string(),
        x => format!("Mode {x}"),
    }
}
