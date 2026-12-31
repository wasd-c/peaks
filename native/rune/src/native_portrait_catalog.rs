//! Canonical character portraits bundled with the renderer. Neither callers
//! nor wire data can provide a path (or a PNG) to this catalogue.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Valorant,
    League,
}

pub struct Entry {
    pub game: Game,
    pub id: &'static str,
    pub names: [&'static str; 3],
    pub aliases: &'static str,
    image: &'static [u8],
}

mod data {
    use super::*;
    include!("native_portrait_catalog_data.rs");
}

pub fn entries() -> &'static [Entry] {
    data::PORTRAITS
}

impl Entry {
    pub const fn bytes(&self) -> &'static [u8] {
        self.image
    }
}

/// Retains only the catalogue position, never the wire string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(u16);

impl Id {
    pub fn from_history(game: Game, wire: &str) -> Option<Self> {
        let key = wire.trim();
        if key.is_empty() || key.len() > 80 {
            return None;
        }
        let index = entries().iter().position(|item| {
            item.game == game
                && (item.id.eq_ignore_ascii_case(key)
                    || item.names.iter().any(|s| s.eq_ignore_ascii_case(key))
                    || (game == Game::League
                        && key.bytes().all(|b| b.is_ascii_digit())
                        && item.aliases.split_whitespace().last() == Some(key)))
        })?;
        Some(Self(index as u16))
    }

    pub fn resolve(game: Game, wire: &str) -> Option<Self> {
        if wire.is_empty() || wire.len() > 64 {
            return None;
        }
        let position = entries().iter().position(|entry| {
            entry.game == game
                && match game {
                    Game::Valorant => entry.id.eq_ignore_ascii_case(wire),
                    Game::League => entry.id == wire,
                }
        })?;
        u16::try_from(position).ok().map(Self)
    }

    pub fn entry(self) -> &'static Entry {
        &entries()[usize::from(self.0)]
    }
}

/// Looks up the existing square Valorant avatar allowlist. This is not the
/// separate full-height report/poster portrait, and accepts no file path.
#[inline(never)]
pub fn square_agent_bytes(id: &str) -> Option<&'static [u8]> {
    Some(Id::resolve(Game::Valorant, id)?.entry().bytes())
}

/// Returns the existing square League avatar allowlist, not the hero splash.
#[inline(never)]
pub fn square_champion_bytes(id: &str) -> Option<&'static [u8]> {
    Some(Id::resolve(Game::League, id)?.entry().bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_league_preview_square_icons_keep_selected_payloads() {
        assert_eq!(
            square_champion_bytes("Ahri"),
            Some(
                include_art!("src/renderer/assets/account-icons/champions/Ahri.png")
                    .as_slice()
            )
        );
        assert_eq!(
            square_champion_bytes("Jinx"),
            Some(
                include_art!("src/renderer/assets/account-icons/champions/Jinx.png")
                    .as_slice()
            )
        );
        assert!(square_champion_bytes("8e253930-4c05-31dd-1b6c-968525494517").is_none());
        assert!(square_champion_bytes("../Ahri").is_none());
    }
    #[test]
    fn existing_live_agent_icons_are_exact_square_catalogue_bytes() {
        assert_eq!(square_agent_bytes("117ed9e3-49f3-6512-3ccf-0cada7e3823b"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/117ed9e3-49f3-6512-3ccf-0cada7e3823b.png").as_slice()));
        assert_eq!(square_agent_bytes("320b2a48-4d9b-a075-30f1-1f93a9b638fa"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/320b2a48-4d9b-a075-30f1-1f93a9b638fa.png").as_slice()));
        assert_eq!(square_agent_bytes("569fdd95-4d10-43ab-ca70-79becc718b46"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/569fdd95-4d10-43ab-ca70-79becc718b46.png").as_slice()));
        assert_eq!(square_agent_bytes("5f8d3a7f-467b-97f3-062c-13acf203c006"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/5f8d3a7f-467b-97f3-062c-13acf203c006.png").as_slice()));
        assert_eq!(square_agent_bytes("707eab51-4836-f488-046a-cda6bf494859"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/707eab51-4836-f488-046a-cda6bf494859.png").as_slice()));
        assert_eq!(square_agent_bytes("8e253930-4c05-31dd-1b6c-968525494517"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/8e253930-4c05-31dd-1b6c-968525494517.png").as_slice()));
        assert_eq!(square_agent_bytes("a3bfb853-43b2-7238-a4f1-ad90e9e46bcc"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/a3bfb853-43b2-7238-a4f1-ad90e9e46bcc.png").as_slice()));
        assert_eq!(square_agent_bytes("add6443a-41bd-e414-f6ad-e58d267f4e95"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/add6443a-41bd-e414-f6ad-e58d267f4e95.png").as_slice()));
        assert_eq!(square_agent_bytes("dade69b4-4f5a-8528-247b-219e5a1facd6"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/dade69b4-4f5a-8528-247b-219e5a1facd6.png").as_slice()));
        assert_eq!(square_agent_bytes("f94c3b30-42be-e959-889c-5aa313dba261"), Some(include_art!("src/peaks/ui/assets/riot/valorant/agents/f94c3b30-42be-e959-889c-5aa313dba261.png").as_slice()));
        assert!(square_agent_bytes("Ahri").is_none());
        assert!(square_agent_bytes("../../some-path.png").is_none());
    }
    #[test]
    fn allowlist_reuses_selected_bytes_and_keeps_game_domains_separate() {
        let omen = "8e253930-4c05-31dd-1b6c-968525494517";
        let val = Id::resolve(Game::Valorant, omen).unwrap();
        assert_eq!(Id::resolve(Game::Valorant, &omen.to_uppercase()), Some(val));
        assert_eq!(
            val.entry().bytes(),
            include_art!(
                "src/peaks/ui/assets/riot/valorant/agents/8e253930-4c05-31dd-1b6c-968525494517.png"
            )
        );
        let ahri = Id::resolve(Game::League, "Ahri").unwrap();
        assert_eq!(
            ahri.entry().bytes(),
            include_art!("src/renderer/assets/account-icons/champions/Ahri.png")
        );
        for bad in [
            "@equipped",
            "ahri",
            "C:\\Ahri.png",
            "../Ahri",
            "https://local/Ahri",
            omen,
        ] {
            assert_eq!(Id::resolve(Game::League, bad), None);
        }
        assert_eq!(Id::resolve(Game::Valorant, "Ahri"), None);
    }
}
