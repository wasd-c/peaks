//! The daily renderer only accepts known numeric settings, in owned-account order.
//! See docs/rune-optimization.md for the preset rationale and sources.
use serde_json::{Value, json};

pub(crate) type Labels = [&'static str; 3];

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Quality,
    Switch,
    Reflex,
    Filtering,
    AntiAliasing,
}
impl Kind {
    pub fn choices(self) -> &'static [u16] {
        match self {
            Self::Quality | Self::Reflex => &[0, 1, 2],
            Self::AntiAliasing => &[0, 2],
            Self::Filtering => &[1, 2, 4, 8, 16],
            Self::Switch => &[0, 1],
        }
    }
}

pub(crate) struct Setting {
    pub key: &'static str,
    pub name: Labels,
    pub kind: Kind,
    preset: Option<[u16; 5]>,
}
use Kind::*;
const fn setting(key: &'static str, name: Labels, kind: Kind, preset: Option<[u16; 5]>) -> Setting {
    Setting {
        key,
        name,
        kind,
        preset,
    }
}
pub(crate) const GRAPHICS: &[Setting] = &[
    setting(
        "material",
        ["Material quality", "Matériaux", "물질 품질"],
        Quality,
        Some([0, 0, 1, 2, 2]),
    ),
    setting(
        "texture",
        ["Texture quality", "Textures", "텍스처 품질"],
        Quality,
        Some([0, 1, 1, 2, 2]),
    ),
    setting(
        "detail",
        ["Detail quality", "Détails", "세부 묘사 품질"],
        Quality,
        Some([0, 0, 1, 1, 2]),
    ),
    setting(
        "ui",
        ["UI quality", "Interface", "UI 품질"],
        Quality,
        Some([0, 1, 1, 2, 2]),
    ),
    setting(
        "antiAliasing",
        ["Anti-aliasing", "Anticrénelage", "안티 앨리어싱"],
        AntiAliasing,
        Some([0, 2, 2, 2, 2]),
    ),
    setting(
        "filtering",
        [
            "Anisotropic filtering",
            "Filtrage anisotrope",
            "이방성 필터링",
        ],
        Filtering,
        Some([1, 4, 8, 16, 16]),
    ),
    setting(
        "clarity",
        ["Improve clarity", "Améliorer la clarté", "선명도 향상"],
        Switch,
        Some([0, 0, 1, 1, 1]),
    ),
    setting(
        "bloom",
        ["Bloom", "Flou lumineux", "블룸"],
        Switch,
        Some([0, 0, 0, 1, 1]),
    ),
    setting(
        "distortion",
        ["Distortion", "Distorsion", "왜곡"],
        Switch,
        Some([0, 0, 0, 0, 1]),
    ),
    setting(
        "shadows",
        ["Cast shadows", "Ombres", "그림자"],
        Switch,
        Some([0, 0, 0, 1, 1]),
    ),
    setting(
        "vignette",
        ["Vignette", "Vignettage", "비네트"],
        Switch,
        Some([0, 0, 0, 0, 1]),
    ),
];
pub(crate) const RENDERING: &[Setting] = &[
    setting(
        "vsync",
        ["VSync", "Synchronisation verticale", "수직 동기화"],
        Switch,
        None,
    ),
    setting(
        "multithreaded",
        [
            "Multithreaded rendering",
            "Rendu multithread",
            "멀티스레드 렌더링",
        ],
        Switch,
        None,
    ),
    setting("reflex", ["NVIDIA Reflex"; 3], Reflex, None),
];
pub(crate) const CAPS: &[(Setting, &str, u16)] = &[
    (
        setting(
            "limitFps",
            ["Always", "En permanence", "항상"],
            Switch,
            None,
        ),
        "maxFps",
        30,
    ),
    (
        setting(
            "limitMenuFps",
            ["In menus", "Dans les menus", "메뉴"],
            Switch,
            None,
        ),
        "maxMenuFps",
        1,
    ),
    (
        setting(
            "limitBackgroundFps",
            ["In background", "En arrière-plan", "백그라운드"],
            Switch,
            None,
        ),
        "maxBackgroundFps",
        1,
    ),
    (
        setting(
            "limitBatteryFps",
            ["On battery", "Sur batterie", "배터리 사용 시"],
            Switch,
            None,
        ),
        "maxBatteryFps",
        1,
    ),
];

fn project_settings(value: &Value) -> Option<Value> {
    let mut result = json!({});
    for (key, value) in value.as_object()? {
        let v = u16::try_from(value.as_u64()?).ok()?;
        if GRAPHICS
            .iter()
            .chain(RENDERING)
            .chain(CAPS.iter().map(|(s, _, _)| s))
            .any(|s| s.key == key && s.kind.choices().contains(&v))
            || CAPS
                .iter()
                .any(|(_, id, min)| key == id && (*min..=1000).contains(&v))
        {
            result[key] = json!(v);
        } else {
            return None;
        }
    }
    Some(result)
}

pub(crate) fn apply_preset(draft: &mut Value, index: usize) {
    for s in GRAPHICS {
        draft[s.key] = json!(s.preset.unwrap()[index]);
    }
}

pub(crate) fn nearest(draft: &Value) -> (usize, bool) {
    let (index, score) = (0..5)
        .map(|i| {
            let score = GRAPHICS
                .iter()
                .filter(|s| draft[s.key] != s.preset.unwrap()[i])
                .count();
            (i, score)
        })
        .min_by_key(|(i, n)| (*n, i.abs_diff(2)))
        .unwrap();
    (index, score == 0)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Status {
    #[default]
    Ready,
    Saved,
    Running,
    Stale,
    Failed,
}
#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub windows: Vec<&'static str>,
    pub windows_only: bool,
    pub windows_failed: bool,
    pub revision: String,
    pub profiles: Vec<Option<Value>>,
    pub sync: bool,
    pub outdated: bool,
    pub unreadable: usize,
    pub applied: usize,
    pub status: Status,
}
impl Snapshot {
    pub fn project(data: &Value) -> Option<Self> {
        let status = match data["status"].as_str()? {
            "ready" => Status::Ready,
            "saved" => Status::Saved,
            "stale" => Status::Stale,
            "running" => Status::Running,
            _ => Status::Failed,
        };
        if !matches!(status, Status::Ready | Status::Saved) {
            return Some(Self {
                status,
                ..Default::default()
            });
        }
        let revision = data["revision"].as_str()?;
        if revision.len() != 32 || !revision.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let rows = data["profiles"].as_array()?;
        if rows.len() > 256 {
            return None;
        }
        let mut profiles = Vec::new();
        for row in rows {
            profiles.push(if row.is_null() {
                None
            } else {
                Some(project_settings(row)?)
            });
        }
        Some(Self {
            windows: ["valorant", "league", "tft", "gameMode", "capture"]
                .into_iter()
                .filter(|key| {
                    data["windows"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(*key)))
                })
                .collect(),
            windows_only: data["windowsOnly"] == true,
            windows_failed: data["windowsFailed"] == true,
            revision: revision.to_owned(),
            profiles,
            sync: data["sync"].as_bool()?,
            outdated: data["outdated"] == true,
            unreadable: data["unreadable"].as_u64().unwrap_or(0).min(256) as usize,
            applied: data["applied"].as_u64().unwrap_or(0).min(256) as usize,
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optimization_presets_are_distinct_and_keep_manual_controls() {
        let mut draft = json!({"reflex":2,"maxFps":165,"multithreaded":1,"vsync":0});
        for i in 0..5 {
            apply_preset(&mut draft, i);
            assert_eq!(nearest(&draft), (i, true));
            assert_eq!(project_settings(&draft), Some(draft.clone()));
            assert_eq!(draft["reflex"], 2);
            assert_eq!(draft["maxFps"], 165);
            assert_eq!(draft["multithreaded"], 1);
        }
        assert!(project_settings(&json!({"path":0})).is_none());
        assert!(project_settings(&json!({"material":4})).is_none());
    }
}
