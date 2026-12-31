//! Compact, closed presentation-only map catalogue derived from Electron assets.
//! No arbitrary path or identity is accepted from a bridge response.
use crate::product_bridge::{MatchDetail, MatchField, MatchGame};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Landscape {
    Valorant(u8),
    League,
    HowlingAbyss,
    Arena,
    Tft,
}
const MAPS: &[(&str, &str, &str, u8)] = &[
    (
        "Kasbah",
        "12452a9d-48c3-0b02-e7eb-0381c3520404",
        "/Game/Maps/HURM/HURM_Bowl/HURM_Bowl",
        0,
    ),
    (
        "Corrode",
        "1c18ab1f-420d-0d8b-71d0-77ad3c439115",
        "/Game/Maps/Rook/Rook",
        1,
    ),
    (
        "Skirmish D",
        "1c7555fc-4bc6-3b98-9674-789d47ef6c50",
        "/Game/Maps/Duel/Duel_Platform/Skirmish_D",
        2,
    ),
    (
        "Basic Training",
        "1f10dab3-4294-3827-fa35-c2aa00213cf3",
        "/Game/Maps/NPEV2/NPEV2",
        3,
    ),
    (
        "Abyss",
        "224b0a95-48b9-f703-1bd8-67aca101a61f",
        "/Game/Maps/Infinity/Infinity",
        4,
    ),
    (
        "Haven",
        "2bee0dc9-4ffe-519b-1cbd-7fbe763a6047",
        "/Game/Maps/Triad/Triad",
        5,
    ),
    (
        "Drift",
        "2c09d728-42d5-30d8-43dc-96a05cc7ee9d",
        "/Game/Maps/HURM/HURM_Helix/HURM_Helix",
        6,
    ),
    (
        "Bind",
        "2c9d57ec-4431-9c5e-2939-8f9ef6dd5cba",
        "/Game/Maps/Duality/Duality",
        7,
    ),
    (
        "Breeze",
        "2fb9a4fd-47b8-4e7d-a969-74b4046ebd53",
        "/Game/Maps/Foxtrot/Foxtrot",
        8,
    ),
    (
        "Lotus",
        "2fe4ed3a-450a-948b-6d6b-e89a78e680a9",
        "/Game/Maps/Jam/Jam",
        9,
    ),
    (
        "Skirmish E",
        "4490f1d6-4818-bf5f-9b3a-9c9a8dbb52ed",
        "/Game/Maps/Duel/Duel_Heady/Skirmish_E",
        2,
    ),
    (
        "The Range",
        "5914d1e0-40c4-cfdd-6b88-eba06347686c",
        "/Game/Maps/PovegliaV2/RangeV2",
        3,
    ),
    (
        "District",
        "690b3ed2-4dff-945b-8223-6da834e30d24",
        "/Game/Maps/HURM/HURM_Alley/HURM_Alley",
        10,
    ),
    (
        "Summit",
        "756da597-416b-c0f2-f47b-afbdf28670bc",
        "/Game/Maps/Plummet/Plummet",
        11,
    ),
    (
        "Ascent",
        "7eaecc1b-4337-bbf6-6ab9-04b8f06b3319",
        "/Game/Maps/Ascent/Ascent",
        12,
    ),
    (
        "Sunset",
        "92584fbe-486a-b1b2-9faa-39b0f486b498",
        "/Game/Maps/Juliett/Juliett",
        13,
    ),
    (
        "Skirmish C",
        "a264de0f-4a04-9c78-c97a-a6b192ce6e86",
        "/Game/Maps/Duel/Duel_3/Skirmish_C",
        2,
    ),
    (
        "Skirmish B",
        "a38a3f9a-4042-844c-8970-a3ac2f7ce93d",
        "/Game/Maps/Duel/Duel_2/Skirmish_B",
        2,
    ),
    (
        "Skirmish A",
        "a9009649-421f-d5d5-f80c-0cbe02c125bb",
        "/Game/Maps/Duel/Duel_1/Skirmish_A",
        2,
    ),
    (
        "Fracture",
        "b529448b-4d60-346e-e89e-00a4c527a405",
        "/Game/Maps/Canyon/Canyon",
        14,
    ),
    (
        "Glitch",
        "d6336a5a-428f-c591-98db-c8a291159134",
        "/Game/Maps/HURM/HURM_HighTide/HURM_HighTide",
        15,
    ),
    (
        "Split",
        "d960549e-485c-e861-8d71-aa9d1aed12a2",
        "/Game/Maps/Bonsai/Bonsai",
        16,
    ),
    (
        "Gauntlet",
        "dd3a1cd9-41b1-50ea-3bd6-a7bb3c5978bd",
        "/Game/Maps/AbilityDraft/AbilityDraft",
        17,
    ),
    (
        "Piazza",
        "de28aa9b-4cbe-1003-320e-6cb3ec309557",
        "/Game/Maps/HURM/HURM_Yard/HURM_Yard",
        18,
    ),
    (
        "Icebox",
        "e2ad5c54-4114-a870-9641-8ea21279579a",
        "/Game/Maps/Port/Port",
        19,
    ),
    (
        "The Range",
        "ee613ee9-28b7-4beb-9666-08db13bb2244",
        "/Game/Maps/Poveglia/Range",
        20,
    ),
    (
        "Pearl",
        "fd267378-4d1d-484f-ff52-77821ed10dc2",
        "/Game/Maps/Pitt/Pitt",
        21,
    ),
];
impl Landscape {
    pub(super) fn from_detail(detail: &MatchDetail) -> Option<Self> {
        match detail.game {
            MatchField::Value(MatchGame::Valorant) => {
                let MatchField::Value(name) = &detail.map else {
                    return None;
                };
                Self::resolve_val(name)
            }
            MatchField::Value(MatchGame::League) => Self::resolve_league(&detail.map),
            MatchField::Value(MatchGame::Tft) => Some(Self::Tft),
            _ => None,
        }
    }
    pub(super) fn resolve_league(map: &MatchField<String>) -> Option<Self> {
        let MatchField::Value(name) = map else {
            return None;
        };
        match name.trim().to_lowercase().as_str() {
            "11"
            | "map11"
            | "summoner's rift"
            | "faille de l'invocateur"
            | "faille de l’invocateur" => Some(Self::League),
            "12" | "map12" | "howling abyss" | "abîme hurlant" => Some(Self::HowlingAbyss),
            "30" | "map30" | "rings of wrath" | "arena" => Some(Self::Arena),
            _ => None,
        }
    }
    pub(super) fn resolve_val(name: &str) -> Option<Self> {
        Self::valorant_map(name).map(|(_, map)| map)
    }

    pub(super) fn valorant_map(name: &str) -> Option<(&'static str, Self)> {
        MAPS.iter()
            .find(|(display, uuid, path, _)| {
                name.eq_ignore_ascii_case(display)
                    || name.eq_ignore_ascii_case(uuid)
                    || name.eq_ignore_ascii_case(path)
                    || path
                        .rsplit('/')
                        .next()
                        .is_some_and(|internal| name.eq_ignore_ascii_case(internal))
            })
            .map(|(display, _, _, id)| (*display, Self::Valorant(*id)))
    }
    pub(super) fn bytes(self) -> Option<&'static [u8]> {
        match self {
            Self::Valorant(0) => Some(include_art!("native/rune/assets/recap-maps/val-00.png")),
            Self::Valorant(1) => Some(include_art!("native/rune/assets/recap-maps/val-01.png")),
            Self::Valorant(2) => Some(include_art!("native/rune/assets/recap-maps/val-02.png")),
            Self::Valorant(3) => Some(include_art!("native/rune/assets/recap-maps/val-03.png")),
            Self::Valorant(4) => Some(include_art!("native/rune/assets/recap-maps/val-04.png")),
            Self::Valorant(5) => Some(include_art!("native/rune/assets/recap-maps/val-05.png")),
            Self::Valorant(6) => Some(include_art!("native/rune/assets/recap-maps/val-06.png")),
            Self::Valorant(7) => Some(include_art!("native/rune/assets/recap-maps/val-07.png")),
            Self::Valorant(8) => Some(include_art!("native/rune/assets/recap-maps/val-08.png")),
            Self::Valorant(9) => Some(include_art!("native/rune/assets/recap-maps/val-09.png")),
            Self::Valorant(10) => Some(include_art!("native/rune/assets/recap-maps/val-10.png")),
            Self::Valorant(11) => Some(include_art!("native/rune/assets/recap-maps/val-11.png")),
            Self::Valorant(12) => Some(include_art!("native/rune/assets/recap-maps/val-12.png")),
            Self::Valorant(13) => Some(include_art!("native/rune/assets/recap-maps/val-13.png")),
            Self::Valorant(14) => Some(include_art!("native/rune/assets/recap-maps/val-14.png")),
            Self::Valorant(15) => Some(include_art!("native/rune/assets/recap-maps/val-15.png")),
            Self::Valorant(16) => Some(include_art!("native/rune/assets/recap-maps/val-16.png")),
            Self::Valorant(17) => Some(include_art!("native/rune/assets/recap-maps/val-17.png")),
            Self::Valorant(18) => Some(include_art!("native/rune/assets/recap-maps/val-18.png")),
            Self::Valorant(19) => Some(include_art!("native/rune/assets/recap-maps/val-19.png")),
            Self::Valorant(20) => Some(include_art!("native/rune/assets/recap-maps/val-20.png")),
            Self::Valorant(21) => Some(include_art!("native/rune/assets/recap-maps/val-21.png")),
            Self::League => Some(include_bytes!("../assets/recap-maps/lol-classic_sru.jpg")),
            Self::HowlingAbyss => Some(include_bytes!("../assets/recap-maps/lol-aram.jpg")),
            Self::Arena => Some(include_bytes!("../assets/recap-maps/lol-cherry.jpg")),
            Self::Tft => Some(include_art!(
                "src/peaks/ui/assets/riot/artwork/tft-default-arena.png"
            )),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn league_backdrops_are_selected_per_map() {
        for (name, key) in [
            ("Summoner's Rift", Landscape::League),
            ("Howling Abyss", Landscape::HowlingAbyss),
            ("30", Landscape::Arena),
        ] {
            assert_eq!(
                Landscape::resolve_league(&MatchField::Value(name.into())),
                Some(key)
            );
            assert!(key.bytes().unwrap().starts_with(&[255, 216]));
        }
        assert_eq!(
            Landscape::resolve_league(&MatchField::Value("The Bandlewood".into())),
            None
        );
    }
    #[test]
    fn all_known_maps_resolve_without_open_paths_or_duplicates() {
        assert_eq!(Landscape::valorant_map("Duality").unwrap().0, "Bind");
        for (display, id, path, key) in MAPS {
            assert_eq!(Landscape::resolve_val(id), Some(Landscape::Valorant(*key)));
            assert_eq!(
                Landscape::resolve_val(path),
                Some(Landscape::Valorant(*key))
            );
            assert!(Landscape::resolve_val(display).is_some());
            #[cfg(feature = "compact-art")]
            rune::raster_rgba_contain(
                Landscape::Valorant(*key).bytes().unwrap(), 768, 768, rune::ImageLimits::new()
            ).expect("daily landscape must decode");
            #[cfg(not(feature = "compact-art"))]
            assert!(
                Landscape::Valorant(*key)
                    .bytes()
                    .unwrap()
                    .starts_with(b"\x89PNG")
            );
        }
        for value in [
            "../../Abyss.png",
            "Abyss/../../",
            "unknown",
            "",
            "Abyss#1234",
        ] {
            assert_eq!(Landscape::resolve_val(value), None);
        }
        assert_eq!(
            Landscape::resolve_val("Abyss"),
            Landscape::resolve_val("Infinity")
        );
    }
}
