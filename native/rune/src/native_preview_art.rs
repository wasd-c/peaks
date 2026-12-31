//! Canonical immutable preview artwork with explicit asset roles. No paths or
//! wire values are accepted. Original art and per-consumer decode sizes remain.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewArt {
    ValRazePosterPortrait,
    ValSovaPosterPortrait,
    ValSagePosterPortrait,
    ValReynaPosterPortrait,
    ValBreachPosterPortrait,
    ValFadePosterPortrait,
    ValViperPosterPortrait,
    ValCypherPosterPortrait,
    ValOmenPosterPortrait,
    ValJettPosterPortrait,
    TftArena,
    TftSentinel,
    TftBriar,
    TftAkali,
    TftAurora,
    TftBard,
    TftJinx,
    TftIllaoi,
    TftBelveth,
    TftFiora,
    LeagueAhriSplash,
    BarlowCondensedExtraBold,
    ValGameMark,
    LeagueGameMark,
    TftGameMark,
}

impl PreviewArt {
    #[inline(never)]
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::ValRazePosterPortrait => crate::native_report_portrait::Agent::resolve("Raze").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValSovaPosterPortrait => crate::native_report_portrait::Agent::resolve("Sova").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValSagePosterPortrait => crate::native_report_portrait::Agent::resolve("Sage").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValReynaPosterPortrait => crate::native_report_portrait::Agent::resolve("Reyna").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValBreachPosterPortrait => crate::native_report_portrait::Agent::resolve("Breach").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValFadePosterPortrait => crate::native_report_portrait::Agent::resolve("Fade").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValViperPosterPortrait => crate::native_report_portrait::Agent::resolve("Viper").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValCypherPosterPortrait => crate::native_report_portrait::Agent::resolve("Cypher").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValOmenPosterPortrait => crate::native_report_portrait::Agent::resolve("Omen").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::ValJettPosterPortrait => crate::native_report_portrait::Agent::resolve("Jett").and_then(crate::native_report_portrait::Agent::poster).expect("known preview portrait"),
            Self::TftArena => include_bytes!("../../../src/peaks/ui/assets/riot/artwork/tft-default-arena.png"),
            Self::TftSentinel => include_bytes!("../../../src/renderer/assets/profiles/tft-units/DA_Sentinel18.png"),
            Self::TftBriar => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Briar.png"),
            Self::TftAkali => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Akali.png"),
            Self::TftAurora => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Aurora.png"),
            Self::TftBard => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Bard.png"),
            Self::TftJinx => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Jinx.png"),
            Self::TftIllaoi => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Illaoi.png"),
            Self::TftBelveth => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Belveth.png"),
            Self::TftFiora => include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Fiora.png"),
            Self::LeagueAhriSplash => include_bytes!("../../../src/renderer/assets/profiles/champions/Ahri.webp"),
            Self::BarlowCondensedExtraBold => include_bytes!("../../../src/renderer/assets/fonts/BarlowCondensed-ExtraBold.ttf"),
            Self::ValGameMark => include_bytes!("../../../src/renderer/assets/account-icons/valorant.png"),
            Self::LeagueGameMark => include_bytes!("../../../src/renderer/assets/profiles/league.svg"),
            Self::TftGameMark => include_bytes!("../../../src/renderer/assets/profiles/tft.svg"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_preview_art_payload_keeps_its_exact_original_bytes() {
        assert_eq!(PreviewArt::ValRazePosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/f94c3b30-42be-e959-889c-5aa313dba261.png"));
        assert_eq!(PreviewArt::ValSovaPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/320b2a48-4d9b-a075-30f1-1f93a9b638fa.png"));
        assert_eq!(PreviewArt::ValSagePosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/569fdd95-4d10-43ab-ca70-79becc718b46.png"));
        assert_eq!(PreviewArt::ValReynaPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/a3bfb853-43b2-7238-a4f1-ad90e9e46bcc.png"));
        assert_eq!(PreviewArt::ValBreachPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/5f8d3a7f-467b-97f3-062c-13acf203c006.png"));
        assert_eq!(PreviewArt::ValFadePosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/dade69b4-4f5a-8528-247b-219e5a1facd6.png"));
        assert_eq!(PreviewArt::ValViperPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/707eab51-4836-f488-046a-cda6bf494859.png"));
        assert_eq!(PreviewArt::ValCypherPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/117ed9e3-49f3-6512-3ccf-0cada7e3823b.png"));
        assert_eq!(PreviewArt::ValOmenPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/8e253930-4c05-31dd-1b6c-968525494517.png"));
        assert_eq!(PreviewArt::ValJettPosterPortrait.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/valorant/portraits/add6443a-41bd-e414-f6ad-e58d267f4e95.png"));
        assert_eq!(PreviewArt::TftArena.bytes(), include_bytes!("../../../src/peaks/ui/assets/riot/artwork/tft-default-arena.png"));
        assert_eq!(PreviewArt::TftSentinel.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/DA_Sentinel18.png"));
        assert_eq!(PreviewArt::TftBriar.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Briar.png"));
        assert_eq!(PreviewArt::TftAkali.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Akali.png"));
        assert_eq!(PreviewArt::TftAurora.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Aurora.png"));
        assert_eq!(PreviewArt::TftBard.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Bard.png"));
        assert_eq!(PreviewArt::TftJinx.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Jinx.png"));
        assert_eq!(PreviewArt::TftIllaoi.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Illaoi.png"));
        assert_eq!(PreviewArt::TftBelveth.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Belveth.png"));
        assert_eq!(PreviewArt::TftFiora.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft-units/TFT17_Fiora.png"));
        assert_eq!(PreviewArt::LeagueAhriSplash.bytes(), include_bytes!("../../../src/renderer/assets/profiles/champions/Ahri.webp"));
        assert_eq!(PreviewArt::BarlowCondensedExtraBold.bytes(), include_bytes!("../../../src/renderer/assets/fonts/BarlowCondensed-ExtraBold.ttf"));
        assert_eq!(PreviewArt::ValGameMark.bytes(), include_bytes!("../../../src/renderer/assets/account-icons/valorant.png"));
        assert_eq!(PreviewArt::LeagueGameMark.bytes(), include_bytes!("../../../src/renderer/assets/profiles/league.svg"));
        assert_eq!(PreviewArt::TftGameMark.bytes(), include_bytes!("../../../src/renderer/assets/profiles/tft.svg"));
        assert_ne!(PreviewArt::ValOmenPosterPortrait.bytes(), crate::native_portrait_catalog::square_agent_bytes("8e253930-4c05-31dd-1b6c-968525494517").unwrap());
        assert_ne!(PreviewArt::ValJettPosterPortrait.bytes(), crate::native_portrait_catalog::square_agent_bytes("add6443a-41bd-e414-f6ad-e58d267f4e95").unwrap());
    }
}
