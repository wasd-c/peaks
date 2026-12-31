//! Local artwork index. Decode only the current picker page (never the whole roster).
use crate::preview_account_edit::Portrait;
use crate::preview_account_launch::Game;
pub(crate) use peaks_rune::native_portrait_catalog::Entry;
use peaks_rune::native_portrait_catalog::{self as assets, Id};
use rune::Image;

pub(crate) const PAGE: usize = 12;

pub(crate) fn game(entry: &Entry) -> Game {
    match entry.game {
        assets::Game::Valorant => Game::Valorant,
        assets::Game::League => Game::League,
    }
}

fn search_key(value: &str) -> String {
    // All localized source names remain searchable. Fold common accents as
    // the renderer does, without a second copy of the full text catalog.
    value
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if ('\u{0300}'..='\u{036f}').contains(&c) {
                return None;
            }
            Some(match c {
                'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
                'ç' => 'c',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' | 'í' => 'i',
                'ô' | 'ö' | 'ó' => 'o',
                'ù' | 'û' | 'ü' | 'ú' => 'u',
                'ñ' => 'n',
                'ÿ' => 'y',
                other => other,
            })
        })
        .collect()
}

pub(crate) fn matches(selected: Game, query: &str) -> Vec<&'static Entry> {
    let query = search_key(query);
    assets::entries()
        .iter()
        .filter(|row| {
            game(row) == selected
                && (query.is_empty()
                    || row
                        .names
                        .iter()
                        .chain([&row.id, &row.aliases])
                        .any(|n| search_key(n).contains(&query)))
        })
        .collect()
}

pub(crate) fn resolve(portrait: &Portrait) -> Option<&'static Entry> {
    let game = match portrait.game() {
        Game::Valorant => assets::Game::Valorant,
        Game::League => assets::Game::League,
        Game::Tft => return None,
    };
    Id::resolve(game, portrait.character_id()).map(Id::entry)
}

pub(crate) fn page_art(entries: &[&'static Entry]) -> Vec<(&'static str, Image)> {
    let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
    let jobs: Vec<_> = entries
        .iter()
        .take(PAGE)
        .map(|row| (row.id, cache.load_scaled(row.bytes(), 56.0, 2.0)))
        .collect();
    jobs.into_iter()
        .filter(|(_, job)| job.wait().is_ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_both_complete_bundled_rosters_with_localized_aliases() {
        assert_eq!(matches(Game::Valorant, "").len(), 30);
        assert_eq!(matches(Game::League, "").len(), 173);
        assert_eq!(matches(Game::League, "아트록스")[0].id, "Aatrox");
        assert_eq!(matches(Game::Valorant, "oMeN")[0].names[0], "Omen");
        assert!(matches(Game::Tft, "").is_empty());
    }
}
