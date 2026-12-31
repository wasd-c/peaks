//! Match only the local renderer catalogue. No remote path comes from a match.
use crate::native_portrait_catalog::Game;
use rune::{El, Image, ImageCache, SurfaceFit, el};
use serde_json::Value;
use std::sync::LazyLock;

static INDEX: &[(&str, usize, usize)] = include!(concat!(env!("OUT_DIR"), "/art-index.rs"));
static DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/art.bin"));

#[cfg(test)]
#[test]
fn all_daily_assets_resolve_and_decode_offline() {
    let decode = |key: &str, data: &[u8], side| {
        rune::raster_rgba_contain(data, side, side, rune::ImageLimits::new())
            .unwrap_or_else(|_| panic!("cannot decode {key}"));
    };
    assert!(!INDEX.is_empty());
    assert!(INDEX.windows(2).all(|pair| pair[0].0 < pair[1].0));
    for (i, &(key, _, _)) in INDEX.iter().enumerate() {
        let asset = Asset::find(key).unwrap();
        assert_eq!(asset, Asset(i));
        if key.starts_with("tft/") {
            // Tile::image reads IHDR width and height directly.
            assert!(asset.bytes().starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"));
        }
        decode(key, asset.bytes(), 80);
    }
    for entry in crate::native_portrait_catalog::entries() {
        decode(entry.id, entry.bytes(), 264);
    }
}
static SETS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../src/renderer/assets/profiles/tft-sets.json"
    ))
    .unwrap()
});
static ARCHIVE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/renderer/data/tft/index.json")).unwrap()
});
static SPRITES: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../src/renderer/assets/profiles/tft.json"
    ))
    .unwrap()
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Asset(usize);
impl Asset {
    pub fn find(key: &str) -> Option<Self> {
        INDEX.binary_search_by_key(&key, |r| r.0).ok().map(Self)
    }
    pub fn bytes(self) -> &'static [u8] {
        let (_, start, len) = INDEX[self.0];
        &DATA[start..start + len]
    }
    pub fn splash(id: crate::native_portrait_catalog::Id) -> Option<Self> {
        (id.entry().game == Game::League)
            .then(|| Self::find(&format!("champions/{}.webp", id.entry().id)))
            .flatten()
    }

    pub fn load(self, cache: &ImageCache) -> Image {
        if INDEX[self.0].0.starts_with("champions/") {
            return cache.load_scaled(self.bytes(), 400., 1.);
        }
        if INDEX[self.0].0.starts_with("tft/") {
            cache.load(self.bytes())
        } else {
            cache.load_scaled(self.bytes(), 80., 1.)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Equipped {
    Card(Asset, Option<Asset>),
    League(u32),
}

impl Equipped {
    pub fn project(row: &Value, game: Game) -> Option<Self> {
        let icons = &row["equippedIcons"];
        match game {
            Game::Valorant => {
                let uuid = icons["valorant"].as_str()?;
                if uuid.len() != 36
                    || !uuid.bytes().enumerate().all(|(i, b)| {
                        if matches!(i, 8 | 13 | 18 | 23) {
                            b == b'-'
                        } else {
                            b.is_ascii_hexdigit()
                        }
                    })
                {
                    return None;
                }
                let id = uuid.to_ascii_lowercase();
                Some(Self::Card(
                    Asset::find(&format!("valorant-cards/{id}-icon.webp"))?,
                    Asset::find(&format!("valorant-cards/{id}-card.webp")),
                ))
            }
            Game::League => {
                let id = icons["league"].as_u64().filter(|n| *n <= 99999)?;
                (row["leagueIconReady"] == true).then_some(Self::League(id as u32))
            }
        }
    }
    pub fn load(self, cache: &ImageCache, wide: bool) -> Image {
        match self {
            Self::Card(icon, cover) => cache.load_scaled(
                if wide { cover.unwrap_or(icon) } else { icon }.bytes(),
                if wide { 400. } else { 144. },
                1.,
            ),
            Self::League(id) => {
                let bytes = std::env::var_os("PEAKS_RUNE_ICONS")
                    .and_then(|root| {
                        let path = std::path::PathBuf::from(root).join(format!("{id}.jpg"));
                        let meta = path.symlink_metadata().ok()?;
                        if !meta.is_file() || meta.len() > 524288 {
                            return None;
                        }
                        std::fs::read(path).ok()
                    })
                    .unwrap_or_default();
                cache.load_scaled(bytes, 144., 1.)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    pub art: Option<Asset>,
    cast: Option<(&'static str, u16)>,
    pub cost: u8,
    names: [&'static str; 3],
    crop: Option<(u32, u32)>,
}
impl Tile {
    pub fn name(self, l: crate::product_read_view::Locale) -> &'static str {
        self.names[match l {
            crate::product_read_view::Locale::En => 0,
            crate::product_read_view::Locale::Fr => 1,
            crate::product_read_view::Locale::Ko => 2,
        }]
    }
    pub fn resolve(kind: &str, key: &str, set: Option<u16>) -> Option<Self> {
        if key.is_empty() || key.len() > 128 {
            return None;
        }
        // Some client archives lower-case Riot IDs. Only accept an unambiguous
        // catalogue match, still scoped to the recorded set below.
        let key = if kind == "champion"
            && ARCHIVE["units"].get(key).is_none()
            && SETS["units"].get(key).is_none()
        {
            static FOLDED: LazyLock<std::collections::HashMap<String, Option<&'static str>>> =
                LazyLock::new(|| {
                    let mut ids = std::collections::HashMap::new();
                    for data in [&ARCHIVE["units"], &SETS["units"]] {
                        for id in data.as_object().unwrap().keys() {
                            let value = ids
                                .entry(id.to_ascii_lowercase())
                                .or_insert(Some(id.as_str()));
                            if *value != Some(id.as_str()) {
                                *value = None;
                            }
                        }
                    }
                    ids
                });
            FOLDED
                .get(&key.to_ascii_lowercase())
                .copied()
                .flatten()
                .unwrap_or(key)
        } else {
            key
        };
        let sprite = &SPRITES[kind][key];
        let modern = match kind {
            "champion" => {
                let unit = &SETS["units"][key];
                let versions = &ARCHIVE["units"][key];
                let version = set.map(|v| v.to_string()).or_else(|| {
                    let prefix = key.strip_prefix("TFT")?.split_once('_')?.0;
                    versions.get(prefix).map(|_| prefix.to_owned())
                });
                if !unit.is_null() && set.is_none_or(|v| unit["set"].as_u64() == Some(v as u64)) {
                    unit
                } else if let Some(v) = version {
                    &versions[v]
                } else if let Some(map) = versions.as_object().filter(|m| m.len() == 1) {
                    map.values().next()?
                } else {
                    &Value::Null
                }
            }
            "trait" => &SETS["traits"][key],
            _ => &Value::Null,
        };
        if kind == "champion" && set.is_some() && modern.is_null() {
            return None;
        }
        let name = |lang: &str| {
            modern["names"][lang]
                .as_str()
                .or_else(|| sprite["names"][lang].as_str())
        };
        let en = name("en")?;
        let mut art = modern["image"]
            .as_str()
            .or_else(|| modern["portrait"].as_str())
            .and_then(Asset::find);
        let mut crop = None;
        if art.is_none()
            && let Some(sheet) = sprite["sprite"].as_str()
        {
            art = Asset::find(&format!("tft/{sheet}"));
            crop = Some((sprite["x"].as_u64()? as u32, sprite["y"].as_u64()? as u32));
        }
        Some(Self {
            art,
            cast: (kind == "champion")
                .then(|| {
                    let set = modern["set"]
                        .as_u64()
                        .and_then(|v| u16::try_from(v).ok())
                        .or(set)?;
                    let (id, _) = SETS["units"]
                        .as_object()?
                        .get_key_value(key)
                        .or_else(|| ARCHIVE["units"].as_object()?.get_key_value(key))?;
                    Some((id.as_str(), set))
                })
                .flatten(),
            cost: modern["cost"].as_u64().unwrap_or(0) as u8,
            names: [en, name("fr").unwrap_or(en), name("ko").unwrap_or(en)],
            crop,
        })
    }
    pub fn image(self, image: Option<&Image>, side: f32) -> El {
        let tile = el().size(side, side).clip_rounded(3.);
        let Some(img) = image else {
            return tile;
        };
        if let Some((x, y)) = self.crop {
            let data = self.art.unwrap().bytes();
            let dim = |i| u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) as f32;
            let scale = side / 48.;
            tile.child(
                el().absolute(-(x as f32) * scale, -(y as f32) * scale)
                    .size(dim(16) * scale, dim(20) * scale)
                    .pixels_fit(img.pixels(), SurfaceFit::Fit),
            )
        } else {
            tile.pixels_fit(img.pixels(), SurfaceFit::Fill)
        }
    }
}

use crate::{
    native_match_view::report_copy as copy,
    product_bridge::{MatchField, TftBoardSummary},
    product_read_view::Locale,
};
use rune::{Color, col, row};
impl TftBoardSummary {
    pub(crate) fn assets(&self) -> Vec<Asset> {
        let mut ids = Vec::new();
        if let MatchField::Value(units) = &self.units {
            for u in units {
                for tile in u.tile.iter().chain(u.items.iter().flatten()) {
                    if let Some(id) = tile.art
                        && !ids.contains(&id)
                    {
                        ids.push(id);
                    }
                }
            }
        }
        ids
    }
}

/// Render saved units only. The compact row and full roster use the same ordering.
pub(crate) fn strip<'a>(
    l: Locale,
    b: &TftBoardSummary,
    get: impl Fn(Asset) -> Option<&'a Image>,
    compact: Option<f32>,
    scope: &str,
) -> Option<El> {
    let MatchField::Value(units) = &b.units else {
        return None;
    };
    if !units.iter().any(|u| u.tile.is_some()) {
        return None;
    }
    let mut sorted: Vec<_> = units.iter().collect();
    sorted.sort_by_key(|u| {
        std::cmp::Reverse((
            match u.item_count {
                MatchField::Value(n) => n,
                _ => 0,
            },
            u.stars,
            u.tile.map(|t| t.cost),
        ))
    });
    let width = compact.unwrap_or(560.);
    let per_row = ((width + 4.) / if compact.is_some() { 35. } else { 62. })
        .floor()
        .clamp(1., 12.) as usize;
    let side = if compact.is_some() {
        ((width + 4.) / (per_row.min(units.len()) as f32) - 4.).clamp(30., 40.)
    } else {
        58.
    };
    let mut board = col().w_full().min_w(0.).gap(4.);
    if let MatchField::Value(traits) = &b.traits {
        let mut active: Vec<_> = traits
            .iter()
            .filter(|t| t.tier > 0 && t.tile.is_some())
            .collect();
        active.sort_by_key(|t| std::cmp::Reverse((t.units, t.tier)));
        let names = active
            .into_iter()
            .map(|t| format!("{} {}", t.units, t.tile.unwrap().name(l)))
            .collect::<Vec<_>>()
            .join("   ");
        if !names.is_empty() {
            let text = copy(names.clone(), 11., 620., false).help(names);
            board = board.child(if compact.is_some() {
                text.truncate_fade()
            } else {
                text.wrap()
            });
        }
    }
    for (row_index, group) in sorted.chunks(per_row).enumerate() {
        // Keep champion names on a shared baseline below the tallest loadout.
        let item_rows = group
            .iter()
            .map(|u| match u.item_count {
                MatchField::Value(n) => n.min(6).div_ceil(3),
                _ => 0,
            })
            .max()
            .unwrap_or_default();
        let mut line = row().gap(4.);
        for (column, &unit) in group.iter().enumerate() {
            let tile = unit.tile;
            let name = tile.map(|t| t.name(l)).unwrap_or("?");
            let stars = "★".repeat(unit.stars as usize);
            let border = Color::srgb(match tile.map(|t| t.cost) {
                Some(2) => 0x5db994,
                Some(3) => 0x639de5,
                Some(4) => 0xc685ee,
                Some(5..) => 0xe5bf63,
                _ => 0x777f91,
            });
            let mut portrait = if let Some(t) = tile {
                t.image(t.art.and_then(&get), side)
            } else {
                el().size(side, side)
                    .center()
                    .child(copy("?", 14., 600., true))
            };
            portrait = portrait
                .border(1.5, border)
                .child(star_badge(unit.stars, side));
            let mut desc = format!("{name} {stars}");
            let size = (side - 2.) / 3.;
            let extra = if item_rows == 0 {
                0.
            } else {
                size * (item_rows as f32 - 0.5)
            };
            let mut slot = col().w(side).h(side + extra).child(portrait);
            if let MatchField::Value(n) = unit.item_count {
                for (i, chunk) in unit.items[..n.min(6)].chunks(3).enumerate() {
                    let mut items = row()
                        .absolute(0., side - size / 2. + size * i as f32)
                        .size(side, size)
                        .center()
                        .gap(1.);
                    for item in chunk {
                        let img = if let Some(t) = item {
                            desc.push_str("  ");
                            desc.push_str(t.name(l));
                            t.image(t.art.and_then(&get), size)
                        } else {
                            el().size(size, size)
                                .center()
                                .child(copy("?", 10., 500., true))
                        };
                        items = items.child(img.border(1., crate::theme::body()));
                    }
                    slot = slot.child(items);
                }
            }
            let mut cell = col().w(side).items_center().gap(2.).child(slot);
            if compact.is_none() {
                cell = cell.child(copy(name, 10., 550., false).truncate_fade());
            }
            cell = cell.role("img").label(desc);
            if !scope.is_empty() && tile.is_some() {
                let key = format!("tft-unit-{scope}-{row_index}-{column}");
                let detail = Tip {
                    key: key.clone(),
                    unit: *unit,
                };
                let keyboard = detail.clone();
                cell = cell
                    .key(key)
                    .hover_tracks_bounds()
                    .on_hover_change(move |s: &mut ReadSurface, over, _| s.show_unit(&detail, over))
                    .focusable(true)
                    .focus_ring(1., 1., border)
                    .on_focus_change(move |s: &mut ReadSurface, focused, tx| {
                        s.show_unit(&keyboard, focused && tx.focus_visible())
                    });
            }
            line = line.child(cell);
        }
        board = board.child(line);
    }
    Some(board)
}

use crate::{product_bridge::TftUnitSummary, product_read_view::ReadSurface, theme as t};
static CASTS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../assets/tft-casts.json")).unwrap());

#[derive(Clone)]
pub(crate) struct Tip {
    pub key: String,
    unit: TftUnitSummary,
}

fn star_badge(stars: u8, side: f32) -> El {
    let (tone, positions): (u32, &[(f32, f32)]) = match stars {
        1 => (0xe4a375, &[(0., 0.)]),
        2 => (0xd8e3f3, &[(-4., 0.), (4., 0.)]),
        3 => (0xffd260, &[(0., 0.), (-4., 6.), (4., 6.)]),
        _ => (0xdbabff, &[(-4., 0.), (4., 0.), (-4., 7.), (4., 7.)]),
    };
    let mut badge = el()
        .absolute(0., 0.)
        .w(side)
        .h(if stars >= 3 { 17. } else { 12. })
        .gradient(Color::srgba(0x070812f0), Color::srgba(0x07081244))
        .a11y_hidden();
    for &(x, y) in positions {
        let star = rune::Shape::new()
            .fill_svg(
                "M5 0 6.5 3.2 10 3.8 7.5 6.2 8.1 10 5 8.2 1.9 10 2.5 6.2 0 3.8 3.5 3.2Z",
                Color::srgb(tone),
            )
            .view_box(10., 10.);
        badge = badge.child(
            el().absolute(side / 2. - 4.25 + x, 1. + y)
                .size(8.5, 8.5)
                .shape(star),
        );
    }
    badge
}
fn number(v: &Value) -> Option<String> {
    let x = v.as_f64()?;
    Some(if x.fract() == 0. {
        format!("{x:.0}")
    } else {
        format!("{x:.1}")
    })
}

impl Tip {
    pub fn view(&self, l: Locale) -> El {
        let tile = self.unit.tile.expect("only resolved champions have a tip");
        let lang = match l {
            Locale::En => 0,
            Locale::Fr => 1,
            Locale::Ko => 2,
        };
        let gold = Color::srgb(0xffda83);
        let mut tip = col()
            .key("tft-cast-tip")
            .anchored_fit(&self.key, rune::Side::Top, rune::Align::Center, 8.)
            .anchored_margin(12.)
            .w(302.)
            .px(15.)
            .py(13.)
            .gap(7.)
            .radius(12.)
            .border(1., t::edge())
            .gradient(t::card(), t::surface())
            .shadow(6., 20., Color::srgba(0x000000aa))
            .inert()
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .child(
                        copy(tile.name(l), 18., 700., false)
                            .min_w(0.)
                            .truncate_fade(),
                    )
                    .child(el().size(26., 17.).child(star_badge(self.unit.stars, 26.)))
                    .child(el().grow(1.))
                    .child(
                        copy(
                            if tile.cost > 0 {
                                format!("{} {}", tile.cost, l.text(["gold", "PO", "골드"]))
                            } else {
                                String::new()
                            },
                            12.,
                            600.,
                            false,
                        )
                        .color(gold),
                    ),
            );
        if let Some((id, set)) = tile.cast {
            let cast = &CASTS["units"][format!("{set}/{id}")];
            let mut meta = format!("Set {set}");
            if let Some(traits) = cast["text"][lang][1].as_str().filter(|v| !v.is_empty()) {
                meta.push_str("   ");
                meta.push_str(traits);
            }
            tip = tip.child(copy(meta, 11., 550., true).wrap());
            if let Some(spell) = cast["text"][lang][0].as_str().filter(|v| !v.is_empty()) {
                tip = tip.child(el().h(1.).w_full().fill(t::edge())).child(
                    copy(spell, 15., 650., false)
                        .color(Color::srgb(0x9acaef))
                        .wrap(),
                );
                let mut stats = vec![];
                if let (Some(a), Some(b)) = (number(&cast["mana"][0]), number(&cast["mana"][1])) {
                    stats.push(format!("{}  {a}/{b}", l.text(["Mana", "Mana", "마나"])));
                }
                if let Some(r) = number(&cast["range"]) {
                    stats.push(format!("{}  {r}", l.text(["Range", "Portée", "사거리"])));
                }
                if !stats.is_empty() {
                    tip = tip.child(copy(stats.join("     "), 12., 500., true));
                }
                for effect in cast["effects"].as_array().into_iter().flatten() {
                    if let (Some(name), Some(value)) = (
                        effect[0][lang].as_str(),
                        number(&effect[1][usize::from(self.unit.stars - 1)]),
                    ) {
                        tip = tip.child(
                            row()
                                .w_full()
                                .gap(6.)
                                .child(
                                    copy(name, 12., 500., true)
                                        .min_w(0.)
                                        .grow(1.)
                                        .truncate_fade(),
                                )
                                .child(copy(value, 12., 650., false)),
                        );
                    }
                }
            }
        }
        let items = self
            .unit
            .items
            .iter()
            .flatten()
            .map(|t| t.name(l))
            .collect::<Vec<_>>();
        if !items.is_empty() {
            tip = tip.child(el().h(1.).w_full().fill(t::edge())).child(
                copy(items.join("  /  "), 12., 560., false)
                    .color(gold)
                    .wrap(),
            );
        }
        tip
    }
}

#[test]
fn ziggs_cast_is_scoped_to_set_and_star_level() {
    let tile = Tile::resolve("champion", "DA_Ziggs19", Some(19)).unwrap();
    assert_eq!(tile.cast, Some(("DA_Ziggs19", 19)));
    assert_eq!(CASTS["units"]["19/DA_Ziggs19"]["text"][1][0], "Hyperbombes");
    assert_eq!(CASTS["units"]["19/DA_Ziggs19"]["effects"][1][1][2], 355);
    assert!(Tile::resolve("champion", "DA_Ziggs19", Some(18)).is_none());
}
