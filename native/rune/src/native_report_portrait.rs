//! Closed public VALORANT character catalogue for report presentation.
//! Never retains arbitrary wire strings or uses them as filesystem paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Agent(u8);

const ENTRIES: [(&str, &str); 30] = [
    ("Astra", "41fb69c1-4189-7b37-f117-bcaf1e96f1bf"),
    ("Breach", "5f8d3a7f-467b-97f3-062c-13acf203c006"),
    ("Brimstone", "9f0d8ba9-4140-b941-57d3-a7ad57c6b417"),
    ("Chamber", "22697a3d-45bf-8dd7-4fec-84a9e28c69d7"),
    ("Clove", "1dbf2edd-4729-0984-3115-daa5eed44993"),
    ("Cypher", "117ed9e3-49f3-6512-3ccf-0cada7e3823b"),
    ("Deadlock", "cc8b64c8-4b25-4ff9-6e7f-37b4da43d235"),
    ("Fade", "dade69b4-4f5a-8528-247b-219e5a1facd6"),
    ("Gekko", "e370fa57-4757-3604-3648-499e1f642d3f"),
    ("Harbor", "95b78ed7-4637-86d9-7e41-71ba8c293152"),
    ("Hush", "ddd5a15c-4fbe-42fa-3789-11a55ca5ee04"),
    ("Iso", "0e38b510-41a8-5780-5e8f-568b2a4f2d6c"),
    ("Jett", "add6443a-41bd-e414-f6ad-e58d267f4e95"),
    ("KAY/O", "601dbbe7-43ce-be57-2a40-4abd24953621"),
    ("Killjoy", "1e58de9c-4950-5125-93e9-a0aee9f98746"),
    ("Miks", "7c8a4701-4de6-9355-b254-e09bc2a34b72"),
    ("Neon", "bb2a4828-46eb-8cd1-e765-15848195d751"),
    ("Omen", "8e253930-4c05-31dd-1b6c-968525494517"),
    ("Phoenix", "eb93336a-449b-9c1b-0a54-a891f7921d69"),
    ("Raze", "f94c3b30-42be-e959-889c-5aa313dba261"),
    ("Reyna", "a3bfb853-43b2-7238-a4f1-ad90e9e46bcc"),
    ("Sage", "569fdd95-4d10-43ab-ca70-79becc718b46"),
    ("Skye", "6f2a04ca-43e0-be17-7f36-b3908627744d"),
    ("Sova", "320b2a48-4d9b-a075-30f1-1f93a9b638fa"),
    ("Tejo", "b444168c-4e35-8076-db47-ef9bf368f384"),
    ("Veto", "92eeef5d-43b5-1d4a-8d03-b3927a09034b"),
    ("Viper", "707eab51-4836-f488-046a-cda6bf494859"),
    ("Vyse", "efba5359-4016-a1e5-7626-b1ae76895940"),
    ("Waylay", "df1cb487-4902-002e-5c17-d28e83e78588"),
    ("Yoru", "7f94d92c-4234-0a36-9646-3a87eb8b5c89"),
];

impl Agent {
    pub fn resolve(raw: &str) -> Option<Self> {
        ENTRIES
            .iter()
            .position(|(name, id)| raw.eq_ignore_ascii_case(name) || raw.eq_ignore_ascii_case(id))
            .map(|i| Self(i as u8))
    }

    pub fn name(self) -> &'static str {
        ENTRIES[usize::from(self.0)].0
    }

    #[cfg(any(feature = "product-read-ui", feature = "preview-ui"))]
    #[inline(never)]
    pub(crate) fn poster(self) -> Option<&'static [u8]> {
        match self.0 {
            #[cfg(feature = "product-read-ui")]
            0 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/41fb69c1-4189-7b37-f117-bcaf1e96f1bf.png"
            )),
            1 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/5f8d3a7f-467b-97f3-062c-13acf203c006.png"
            )),
            #[cfg(feature = "product-read-ui")]
            2 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/9f0d8ba9-4140-b941-57d3-a7ad57c6b417.png"
            )),
            #[cfg(feature = "product-read-ui")]
            3 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/22697a3d-45bf-8dd7-4fec-84a9e28c69d7.png"
            )),
            #[cfg(feature = "product-read-ui")]
            4 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/1dbf2edd-4729-0984-3115-daa5eed44993.png"
            )),
            5 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/117ed9e3-49f3-6512-3ccf-0cada7e3823b.png"
            )),
            #[cfg(feature = "product-read-ui")]
            6 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/cc8b64c8-4b25-4ff9-6e7f-37b4da43d235.png"
            )),
            7 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/dade69b4-4f5a-8528-247b-219e5a1facd6.png"
            )),
            #[cfg(feature = "product-read-ui")]
            8 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/e370fa57-4757-3604-3648-499e1f642d3f.png"
            )),
            #[cfg(feature = "product-read-ui")]
            9 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/95b78ed7-4637-86d9-7e41-71ba8c293152.png"
            )),
            #[cfg(feature = "product-read-ui")]
            10 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/ddd5a15c-4fbe-42fa-3789-11a55ca5ee04.png"
            )),
            #[cfg(feature = "product-read-ui")]
            11 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/0e38b510-41a8-5780-5e8f-568b2a4f2d6c.png"
            )),
            12 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/add6443a-41bd-e414-f6ad-e58d267f4e95.png"
            )),
            #[cfg(feature = "product-read-ui")]
            13 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/601dbbe7-43ce-be57-2a40-4abd24953621.png"
            )),
            #[cfg(feature = "product-read-ui")]
            14 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/1e58de9c-4950-5125-93e9-a0aee9f98746.png"
            )),
            #[cfg(feature = "product-read-ui")]
            15 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/7c8a4701-4de6-9355-b254-e09bc2a34b72.png"
            )),
            #[cfg(feature = "product-read-ui")]
            16 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/bb2a4828-46eb-8cd1-e765-15848195d751.png"
            )),
            17 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/8e253930-4c05-31dd-1b6c-968525494517.png"
            )),
            #[cfg(feature = "product-read-ui")]
            18 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/eb93336a-449b-9c1b-0a54-a891f7921d69.png"
            )),
            19 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/f94c3b30-42be-e959-889c-5aa313dba261.png"
            )),
            20 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/a3bfb853-43b2-7238-a4f1-ad90e9e46bcc.png"
            )),
            21 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/569fdd95-4d10-43ab-ca70-79becc718b46.png"
            )),
            #[cfg(feature = "product-read-ui")]
            22 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/6f2a04ca-43e0-be17-7f36-b3908627744d.png"
            )),
            23 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/320b2a48-4d9b-a075-30f1-1f93a9b638fa.png"
            )),
            #[cfg(feature = "product-read-ui")]
            24 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/b444168c-4e35-8076-db47-ef9bf368f384.png"
            )),
            #[cfg(feature = "product-read-ui")]
            25 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/92eeef5d-43b5-1d4a-8d03-b3927a09034b.png"
            )),
            26 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/707eab51-4836-f488-046a-cda6bf494859.png"
            )),
            #[cfg(feature = "product-read-ui")]
            27 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/efba5359-4016-a1e5-7626-b1ae76895940.png"
            )),
            #[cfg(feature = "product-read-ui")]
            28 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/df1cb487-4902-002e-5c17-d28e83e78588.png"
            )),
            #[cfg(feature = "product-read-ui")]
            29 => Some(include_art!(
                "src/peaks/ui/assets/riot/valorant/portraits/7f94d92c-4234-0a36-9646-3a87eb8b5c89.png"
            )),

            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognized_agent_is_always_canonical_and_unknown_text_is_discarded() {
        for (name, id) in ENTRIES {
            let from_name = Agent::resolve(name).unwrap();
            assert_eq!(Agent::resolve(id), Some(from_name));
            assert_eq!(from_name.name(), name);
            #[cfg(all(feature = "product-read-ui", not(feature = "compact-art")))]
            assert!(from_name.poster().unwrap().starts_with(b"\x89PNG"));
            #[cfg(feature = "compact-art")]
            rune::raster_rgba_contain(from_name.poster().unwrap(), 800, 800, rune::ImageLimits::new())
                .expect("daily report portrait must decode");
        }
        for invalid in [
            "../../Astra.png",
            "wire-agent-canary",
            "Sova#1234",
            "",
            " Astra ",
        ] {
            assert_eq!(Agent::resolve(invalid), None);
        }
    }
}
