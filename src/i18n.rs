//! Bilingual (Korean / English) localization helpers for FanMonitor.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

impl Lang {
    pub fn from_str_code(s: &str) -> Self {
        if s.to_ascii_lowercase().starts_with("en") {
            Lang::En
        } else {
            Lang::Ko
        }
    }

    pub fn as_code(self) -> &'static str {
        match self {
            Lang::Ko => "ko",
            Lang::En => "en",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Lang::Ko => "한국어",
            Lang::En => "English",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Lang::Ko => Lang::En,
            Lang::En => Lang::Ko,
        }
    }
}

pub fn t(lang: Lang, ko: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ko => ko,
        Lang::En => en,
    }
}

pub fn profile_texts(id: &str, lang: Lang) -> (&'static str, &'static str, &'static str) {
    match (id, lang) {
        ("ultra_quiet", Lang::Ko) => (
            "초저소음 (경량 작업)",
            "웹 서핑 · 문서 · 영상 시청",
            "터보 부스트 OFF, 수동 냉각, 효율 코어 전용, 1.8GHz 제한, EPP 90",
        ),
        ("ultra_quiet", Lang::En) => (
            "Ultra Quiet (Light)",
            "Web · Docs · Video Playback",
            "Turbo OFF, Passive cool, E-cores only, 1.8GHz cap, EPP 90",
        ),
        ("quiet", Lang::Ko) => (
            "저소음 (일반·코딩)",
            "IDE · 멀티태스킹 · 화상회의",
            "터보 부스트 OFF, 수동 냉각, 효율 코어 선호, 2.2GHz 제한, EPP 75",
        ),
        ("quiet", Lang::En) => (
            "Quiet (Daily & Code)",
            "IDE · Multitasking · Calls",
            "Turbo OFF, Passive cool, Prefer E-cores, 2.2GHz cap, EPP 75",
        ),
        ("balanced", Lang::Ko) => (
            "균형 (기본)",
            "일상 작업 · 자동 부스트",
            "효율적 터보 부스트와 자동 코어 스케줄링으로 균형 유지",
        ),
        ("balanced", Lang::En) => (
            "Balanced (Default)",
            "Everyday · Auto Boost",
            "Efficient Turbo Boost and automatic core scheduling",
        ),
        ("performance", Lang::Ko) => (
            "고성능 (무거운 작업)",
            "빌드 · 렌더링 · AI · 게임",
            "터보 부스트 적극적, 성능 코어 선호, 클럭 제한 해제",
        ),
        ("performance", Lang::En) => (
            "Performance (Heavy)",
            "Builds · Rendering · AI · Gaming",
            "Aggressive Turbo Boost, Prefer P-cores, uncapped clocks",
        ),
        (_, Lang::Ko) => ("사용자 지정", "내 맞춤 프리셋 · 바로 설정", ""),
        (_, Lang::En) => ("Custom Mode", "Your Preset · Quick Edit", ""),
    }
}

pub fn overlay_label(guid: &str, lang: Lang) -> &'static str {
    match (guid, lang) {
        ("961cc777-2547-4f9d-8174-7d86181b8a7a", Lang::Ko) => "최고 전원 효율성",
        ("961cc777-2547-4f9d-8174-7d86181b8a7a", Lang::En) => "Best Power Efficiency",
        ("ded574b5-45a0-4f42-8737-46345c09c238", Lang::Ko) => "최고 성능",
        ("ded574b5-45a0-4f42-8737-46345c09c238", Lang::En) => "Best Performance",
        (_, Lang::Ko) => "균형 조정",
        (_, Lang::En) => "Balanced",
    }
}

pub fn boost_label(code: u32, lang: Lang) -> &'static str {
    match (code, lang) {
        (0, Lang::Ko) => "[0] 사용 안 함 (팬소음 최소)",
        (0, Lang::En) => "[0] Disabled (Lowest Noise)",
        (1, Lang::Ko) => "[1] 사용",
        (1, Lang::En) => "[1] Enabled",
        (2, Lang::Ko) => "[2] 적극적 (Aggressive)",
        (2, Lang::En) => "[2] Aggressive",
        (3, Lang::Ko) => "[3] 효율적으로 활성화",
        (3, Lang::En) => "[3] Efficient Enabled",
        (4, Lang::Ko) => "[4] 적극적으로 효율화",
        (4, Lang::En) => "[4] Efficient Aggressive",
        (5, Lang::Ko) => "[5] 보장될 때 적극적",
        (5, Lang::En) => "[5] Aggressive At Guaranteed",
        (6, Lang::Ko) => "[6] 보장될 때 적극적 효율화",
        (6, Lang::En) => "[6] Efficient Aggressive At Guaranteed",
        (_, Lang::Ko) => "기타",
        (_, Lang::En) => "Other",
    }
}

pub fn boost_short(code: u32, lang: Lang) -> &'static str {
    match (code, lang) {
        (0, _) => "OFF",
        (1, Lang::Ko) => "사용",
        (1, Lang::En) => "ON",
        (2, Lang::Ko) => "적극적",
        (2, Lang::En) => "Aggressive",
        (3, Lang::Ko) => "효율적",
        (3, Lang::En) => "Efficient",
        (_, Lang::Ko) => "활성",
        (_, Lang::En) => "Active",
    }
}

pub fn cooling_label(code: u32, lang: Lang) -> &'static str {
    match (code, lang) {
        (0, Lang::Ko) => "수동 (Passive - 클럭 먼저 낮춤)",
        (0, Lang::En) => "Passive (Throttle CPU before fan)",
        (_, Lang::Ko) => "활성 (Active - 팬 먼저 가속)",
        (_, Lang::En) => "Active (Ramp fan before throttling)",
    }
}

pub fn cooling_short(code: u32, lang: Lang) -> &'static str {
    match (code, lang) {
        (0, Lang::Ko) => "수동(Passive)",
        (0, Lang::En) => "Passive",
        (_, Lang::Ko) => "활성(Active)",
        (_, Lang::En) => "Active",
    }
}

pub fn sched_label(code: u32, lang: Lang) -> &'static str {
    match (code, lang) {
        (0, Lang::Ko) => "모든 프로세서",
        (0, Lang::En) => "All Processors",
        (1, Lang::Ko) => "성능 코어 전용",
        (1, Lang::En) => "Performant Cores Only",
        (2, Lang::Ko) => "성능 코어 선호",
        (2, Lang::En) => "Prefer Performant Cores",
        (3, Lang::Ko) => "효율 코어 전용 (저발열)",
        (3, Lang::En) => "Efficient Cores Only (Coolest)",
        (4, Lang::Ko) => "효율 코어 선호 (저소음)",
        (4, Lang::En) => "Prefer Efficient Cores (Quiet)",
        (_, Lang::Ko) => "자동 (Windows 기본)",
        (_, Lang::En) => "Automatic (Windows Default)",
    }
}

pub fn samsung_mode_label(raw: &str, lang: Lang) -> String {
    match (raw, lang) {
        ("1", Lang::Ko) => "조용함 (Quiet)".to_string(),
        ("1", Lang::En) => "Quiet".to_string(),
        ("2", Lang::Ko) => "최적화 (Optimized)".to_string(),
        ("2", Lang::En) => "Optimized".to_string(),
        ("3", Lang::Ko) => "무소음 (Silent)".to_string(),
        ("3", Lang::En) => "Silent".to_string(),
        ("6", Lang::Ko) => "고성능 (High Performance)".to_string(),
        ("6", Lang::En) => "High Performance".to_string(),
        (x, Lang::Ko) => format!("모드 {x}"),
        (x, Lang::En) => format!("Mode {x}"),
    }
}
