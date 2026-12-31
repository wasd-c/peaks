//! Synthetic poster rendering and a simulated share sink. No account lookup,
//! desktop capture, clipboard, filesystem, native sharing or network I/O.
use crate::preview_rating_tags::Tags;
use rune::tok::{Family, TextStyle};
use rune::{
    Color, El, Env, Image, ImageCache, Pixels, Runtime, SurfaceFit, el, encode_png_rgba8, row, text,
};
use std::sync::Arc;

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 900;
const KEY: &str = "match-poster";
const BODY: [u8; 3] = [8, 9, 11];
const LIGHT: [u8; 3] = [99, 124, 188];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Win,
    Loss,
    Draw,
}

impl Outcome {
    fn label(self, lang: usize) -> &'static str {
        match self {
            Self::Win => ["Victory", "Victoire", "승리"][lang],
            Self::Loss => ["Defeat", "Défaite", "패배"][lang],
            Self::Draw => ["Draw", "Nul", "무승부"][lang],
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Win => "win",
            Self::Loss => "loss",
            Self::Draw => "draw",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Win => Color::srgb(0x56dfbb),
            Self::Loss => Color::srgb(0xff7b88),
            Self::Draw => Color::srgb(0xffffff),
        }
    }
}

/// Already projected by the owner from a synthetic, visible match.
/// Nothing here gives the renderer access to other players or local accounts.
#[derive(Clone, Copy)]
pub(crate) struct Summary {
    pub(crate) game: &'static str,
    pub(crate) result: Outcome,
    pub(crate) map: Option<&'static str>,
    pub(crate) mode: &'static str,
    pub(crate) score: [u8; 2],
    pub(crate) player: Option<&'static str>,
    pub(crate) character: Option<&'static str>,
    pub(crate) kda: Option<[u16; 3]>,
    pub(crate) combat_score: Option<u16>,
    pub(crate) damage_per_round: Option<u16>,
    pub(crate) tags: Tags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Locked,
    Streamer,
    Stale,
    Capture,
    Encode,
}

pub(crate) struct Artifact {
    pub(crate) filename: String,
    pub(crate) caption: String,
    png: Arc<[u8]>,
    pixels: Pixels,
}

impl Artifact {
    pub(crate) fn png(&self) -> &[u8] {
        &self.png
    }

    pub(crate) fn png_shared(&self) -> Arc<[u8]> {
        self.png.clone()
    }

    pub(crate) fn pixels(&self) -> &Pixels {
        &self.pixels
    }
}

pub(crate) struct Draft {
    generation: u64,
    streamer: bool,
    artifact: Artifact,
}

impl Draft {
    /// Check the current generation/privacy flags before preview and again at
    /// the simulated share sink. A streamer draft was rendered using an
    /// alias and cannot be reused when the privacy mode changes.
    pub(crate) fn disclose(
        &self,
        generation: u64,
        locked: bool,
        streamer: bool,
    ) -> Result<&Artifact, Error> {
        allowed(locked)?;
        if self.streamer != streamer {
            return Err(Error::Streamer);
        }
        if self.generation != generation {
            return Err(Error::Stale);
        }
        Ok(&self.artifact)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    CopyImage,
    SaveImage,
    Share,
}

#[derive(Default)]
pub(crate) struct PreviewSink {
    pub(crate) last: Option<Action>,
}

impl PreviewSink {
    /// Records a fixture success, never attempts a real platform operation.
    pub(crate) fn simulate(
        &mut self,
        draft: &Draft,
        action: Action,
        generation: u64,
        locked: bool,
        streamer: bool,
    ) -> Result<(), Error> {
        draft.disclose(generation, locked, streamer)?;
        self.last = Some(action);
        Ok(())
    }
}

fn allowed(locked: bool) -> Result<(), Error> {
    if locked { Err(Error::Locked) } else { Ok(()) }
}

fn public_summary(mut summary: Summary, lang: usize, streamer: bool) -> Summary {
    if streamer {
        // Replace identity before constructing any Rune element or bytes.
        // Do not create a player identity on a summary without a visible owner.
        summary.player = summary
            .player
            .and_then(clean)
            .map(|_| ["Player 1", "Joueur 1", "플레이어 1"][lang]);
    }
    summary
}

fn clean(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()
        && text.chars().take(65).count() <= 64
        && !text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        }))
    .then_some(text)
}

fn filename(s: &Summary) -> String {
    let game = clean(s.game).unwrap_or("game");
    let map = s.map.and_then(clean).unwrap_or("match");
    let mut slug = String::new();
    for c in format!("{game}-{map}-{}", s.result.key()).chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("peaks-{}.png", slug.trim_end_matches('-'))
}

fn caption(s: &Summary, lang: usize) -> String {
    let result = s.result.label(lang);
    let game = clean(s.game).unwrap_or("Peaks");
    let map = s.map.and_then(clean).unwrap_or(game);
    let [a, b] = s.score;
    let kda = s
        .kda
        .map(|[k, d, a]| format!("\n{k} / {d} / {a} K/D/A"))
        .unwrap_or_default();
    match lang {
        1 => format!(
            "{result} sur {map} : {a} - {b}{kda}\nRésumé de la partie de {game}, créé avec Peaks."
        ),
        2 => format!("{map} {result}: {a} - {b}{kda}\nPeaks로 만든 {game} 경기 요약."),
        _ => format!("{result} on {map}: {a} - {b}{kda}\n{game} match recap, made with Peaks."),
    }
}

pub(crate) fn prepare(
    summary: &Summary,
    lang: usize,
    generation: u64,
    locked: bool,
    streamer: bool,
) -> Result<Draft, Error> {
    allowed(locked)?;
    let lang = if lang < 3 { lang } else { 0 };
    let summary = public_summary(*summary, lang, streamer);
    let pixels = render(summary, lang)?;
    let png = encode_captured_poster(&pixels)?;
    Ok(Draft {
        generation,
        streamer,
        artifact: Artifact {
            filename: filename(&summary),
            caption: caption(&summary, lang),
            png: png.into(),
            pixels,
        },
    })
}

fn map_art(summary: &Summary) -> Option<&'static [u8]> {
    match (summary.game, summary.map) {
        ("VALORANT", Some("Abyss")) => Some(crate::profile_art::valorant_maps::ABYSS),
        ("VALORANT", Some("Haven")) => Some(include_bytes!(
            "../../../src/peaks/ui/assets/riot/valorant/maps/2bee0dc9-4ffe-519b-1cbd-7fbe763a6047.png"
        )),
        ("VALORANT", Some("Lotus")) => Some(crate::profile_art::valorant_maps::LOTUS),
        ("VALORANT", _) => Some(crate::profile_art::valorant_maps::ASCENT),
        ("League of Legends", _) | ("LOL", _) => Some(include_bytes!(
            "../../../src/peaks/ui/assets/riot/artwork/lol-summoners-rift.png"
        )),
        ("Teamfight Tactics", _) | ("TFT", _) => {
            Some(peaks_rune::native_preview_art::PreviewArt::TftArena.bytes())
        }
        _ => None,
    }
}

fn portrait_art(summary: &Summary) -> Option<&'static [u8]> {
    match (summary.game, summary.character) {
        ("VALORANT", Some("Omen")) => {
            Some(peaks_rune::native_preview_art::PreviewArt::ValOmenPosterPortrait.bytes())
        }
        ("VALORANT", Some("Jett")) => {
            Some(peaks_rune::native_preview_art::PreviewArt::ValJettPosterPortrait.bytes())
        }
        _ => None,
    }
}

fn ready(image: Option<Image>) -> Option<(u32, u32, Vec<u8>)> {
    let image = image?;
    image.wait().ok()?;
    image.pixels().to_rgba()
}

fn crop_portrait((width, height, rgba): (u32, u32, Vec<u8>)) -> Option<Pixels> {
    let (w, h) = (width as usize, height as usize);
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for (i, p) in rgba.chunks_exact(4).enumerate() {
        if p[3] >= 16 {
            l = l.min(i % w);
            r = r.max(i % w + 1);
            t = t.min(i / w);
            b = b.max(i / w + 1);
        }
    }
    if l >= r || t >= b {
        return None;
    }
    let mut out = Vec::with_capacity((r - l) * (b - t) * 4);
    for y in t..b {
        out.extend_from_slice(&rgba[(y * w + l) * 4..(y * w + r) * 4]);
    }
    Some(Pixels::from_rgba((r - l) as u32, (b - t) as u32, out))
}

// Fixed print coordinates. Compose the map, light and clipped ascending slash
// in one CPU pixel layer to avoid needing a shader, a window or a GPU target.
fn backdrop(map: Option<(u32, u32, Vec<u8>)>) -> Pixels {
    let mut rgba = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    let mut noise = 7189u32;
    let map_scale = map
        .as_ref()
        .map(|(w, h, _)| (WIDTH as f32 / *w as f32).max(HEIGHT as f32 / *h as f32));
    for y in 0..HEIGHT {
        let down = y as f32 / HEIGHT as f32;
        let edge = 1048.0 - 331.0 * down;
        let beam = if down <= 0.55 {
            down / 0.55
        } else {
            (1. - down) / 0.45
        };
        for x in 0..WIDTH {
            let at = x as f32;
            let right = ((at / WIDTH as f32 - 0.35) / 0.59).clamp(0.0, 1.0);
            let band = at >= edge && at < edge + 352.0;
            let line = (at - edge).abs() < 0.65 || (at - edge - 374.0).abs() < 0.65;
            let mut color = BODY.map(f32::from);
            if let (Some((w, h, m)), Some(scale)) = (&map, map_scale) {
                let xx = ((at - WIDTH as f32 / 2.0) / scale + *w as f32 / 2.0)
                    .clamp(0.0, (*w - 1) as f32) as usize;
                let yy = ((y as f32 - HEIGHT as f32 / 2.0) / scale + *h as f32 / 2.0)
                    .clamp(0.0, (*h - 1) as f32) as usize;
                let i = (yy * (*w as usize) + xx) * 4;
                let base_alpha = 0.28 * right;
                let opacity = if band {
                    base_alpha + 0.56 * (1. - base_alpha)
                } else {
                    base_alpha
                };
                for c in 0..3 {
                    color[c] += (m[i + c] as f32 - color[c]) * opacity;
                }
            }
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = if noise >> 25 == 0 {
                2.0 + (noise & 3) as f32
            } else {
                0.0
            };
            for c in 0..3 {
                if band {
                    color[c] += (LIGHT[c] as f32 - color[c]) * 0.35 * beam;
                }
                if line {
                    color[c] += (255.0 - color[c]) * 0.24;
                }
                rgba.push((color[c] + grain).clamp(0.0, 255.0).round() as u8);
            }
            rgba.push(255);
        }
    }
    Pixels::from_rgba(WIDTH, HEIGHT, rgba)
}

// A decorative map name uses the same bundled display font as the poster.
// Rune has no native stroked-text primitive, so capture the text mask at its
// print resolution and derive a narrow outline. The mask is only 670 × 220;
// rotate while copying it into the final RGBA layer. Do not retain the mask.
const MAP_STROKE_W: u32 = 670;
const MAP_STROKE_H: u32 = 220;

fn map_outline(name: &str) -> Option<Pixels> {
    fn mask_view(name: &String, _: &mut rune::Cx<String>) -> El {
        el().key("map-outline-mask")
            .size(MAP_STROKE_W as f32, MAP_STROKE_H as f32)
            .fill(Color::srgb(0))
            .child(
                text(name.clone())
                    .font(TextStyle::new(200., 800.).family(Family::Named("Barlow Condensed")))
                    .w_full()
                    .truncate()
                    .color(Color::srgb(0xffffff)),
            )
    }
    let mut runtime = Runtime::new(
        name.to_uppercase(),
        mask_view,
        (MAP_STROKE_W as f32, MAP_STROKE_H as f32),
        Env::new(true, 1.),
    );
    runtime.add_static_font(
        peaks_rune::native_preview_art::PreviewArt::BarlowCondensedExtraBold.bytes(),
    );
    runtime.frame(0.);
    let mask = runtime.capture_subtree_pixels("map-outline-mask").ok()?;
    mask.with_rgba(|w, h, rgba| {
        if (w, h) != (MAP_STROKE_W, MAP_STROKE_H) {
            return None;
        }
        let coverage = |x: i32, y: i32| -> u8 {
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                0
            } else {
                rgba[(y as usize * w as usize + x as usize) * 4]
            }
        };
        let mut rotated = vec![255u8; (w * h * 4) as usize];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let center = coverage(x, y);
                let neighbours = [
                    center,
                    coverage(x - 1, y),
                    coverage(x + 1, y),
                    coverage(x, y - 1),
                    coverage(x, y + 1),
                ];
                let outer = neighbours.iter().copied().max().unwrap_or(center);
                let inner = neighbours.iter().copied().min().unwrap_or(center);
                // 14% opacity, with the original 1.5px-wide stroke's antialiasing.
                let a = ((outer - inner) as f32 * 0.14 * 0.75).round() as u8;
                let i = (((w as i32 - 1 - x) * h as i32 + y) * 4 + 3) as usize;
                rotated[i] = a;
            }
        }
        Some(Pixels::from_rgba(h, w, rotated))
    })
    .flatten()
}

struct Scene {
    summary: Summary,
    lang: usize,
    backdrop: Pixels,
    map_outline: Option<Pixels>,
    portrait: Option<Pixels>,
    mark: Option<Pixels>,
}

fn copy_at(
    copy: impl Into<String>,
    size: f32,
    mono: bool,
    x: f32,
    y: f32,
    width: f32,
    color: Color,
) -> El {
    let style = if mono {
        TextStyle::new(size, 400.0).family(Family::Named("IBM Plex Mono"))
    } else {
        TextStyle::new(size, 800.0).family(Family::Named("Barlow Condensed"))
    };
    text(copy.into())
        .font(style)
        .color(color)
        .w(width)
        .truncate()
        .absolute(x, y)
}

fn draw(s: &Scene, _: &mut rune::Cx<Scene>) -> El {
    let sum = &s.summary;
    let l = s.lang;
    let ink = Color::srgb(0xffffff);
    let muted = Color::srgb(0xa5a8b0);
    let body = Color::srgb(0x08090b);
    let mut view = el()
        .key(KEY)
        .size(WIDTH as f32, HEIGHT as f32)
        .fill(body)
        .child(
            el().size(WIDTH as f32, HEIGHT as f32)
                .absolute(0.0, 0.0)
                .pixels_fit(&s.backdrop, SurfaceFit::Fit),
        );
    if let Some(outline) = &s.map_outline {
        // Incumbent canvas is translated to (1538, 767) and rotated −90°.
        view = view.child(
            el().size(MAP_STROKE_H as f32, MAP_STROKE_W as f32)
                .absolute(1338., 97.)
                .pixels_fit(outline, SurfaceFit::Fit)
                .a11y_hidden(),
        );
    }
    if let Some(portrait) = &s.portrait {
        view = view.child(
            el().size(700.0, 728.0)
                .absolute(818.0, 107.0)
                .pixels_fit(portrait, SurfaceFit::Fit),
        );
    }
    view = view.child(
        el().absolute(0., 805.)
            .w(WIDTH as f32)
            .h(95.)
            .gradient(body.alpha(0.), body)
            .a11y_hidden(),
    );
    let mode = clean(sum.mode).unwrap_or(["Match", "Partie", "경기"][l]);
    let map = sum
        .map
        .and_then(clean)
        .or_else(|| clean(sum.game))
        .unwrap_or("Peaks");
    view = view
        .child(
            copy_at(
                format!("{mode} / {map}").to_uppercase(),
                22.0,
                true,
                76.0,
                57.0,
                1120.0,
                ink,
            )
            .font(
                TextStyle::new(22., 600.)
                    .family(Family::Named("IBM Plex Mono"))
                    .tracking(1.),
            ),
        )
        .child(
            copy_at("PEAKS", 38.0, false, 1404.0, 41.0, 138.0, ink).font(
                TextStyle::new(38., 800.)
                    .family(Family::Named("Barlow Condensed"))
                    .tracking(2.),
            ),
        )
        .child(copy_at(
            sum.result.label(l).to_uppercase(),
            192.0,
            false,
            68.0,
            85.0,
            786.0,
            ink,
        ))
        .child(
            el().size(48.0, 5.0)
                .absolute(78.0, 312.0)
                .fill(sum.result.color()),
        )
        .child(copy_at(
            format!("{} — {}", sum.score[0], sum.score[1]),
            88.0,
            false,
            74.0,
            305.0,
            480.0,
            ink,
        ))
        .child(copy_at(
            ["FINAL SCORE", "SCORE FINAL", "최종 점수"][l],
            15.0,
            true,
            80.0,
            407.0,
            440.0,
            muted,
        ));
    if let Some(mark) = &s.mark {
        view = view.child(
            el().size(40.0, 40.0)
                .absolute(1350.0, 46.0)
                .pixels_fit(mark, SurfaceFit::Fit),
        );
    }
    if let Some(player) = sum.player.and_then(clean) {
        view = view.child(
            copy_at(player, 27.0, true, 78.0, 468.0, 690.0, ink)
                .font(TextStyle::new(27., 600.).family(Family::Named("IBM Plex Mono"))),
        );
    }
    if let Some([k, d, a]) = sum.kda {
        view = view
            .child(copy_at(
                format!("{k} / {d} / {a}"),
                116.0,
                false,
                72.0,
                495.0,
                708.0,
                ink,
            ))
            .child(copy_at(
                [
                    "KILLS / DEATHS / ASSISTS",
                    "ÉLIMINATIONS / MORTS / ASSISTANCES",
                    "처치 / 사망 / 도움",
                ][l],
                16.0,
                true,
                80.0,
                631.0,
                690.0,
                muted,
            ));
    }
    let metrics = [
        (
            sum.combat_score,
            [
                "AVG. COMBAT SCORE",
                "SCORE DE COMBAT MOYEN",
                "평균 전투 점수",
            ][l],
        ),
        (
            sum.damage_per_round,
            ["DAMAGE / ROUND", "DÉGÂTS / MANCHE", "라운드당 피해량"][l],
        ),
    ];
    for (i, (value, label)) in metrics
        .into_iter()
        .filter_map(|(v, label)| v.map(|v| (v, label)))
        .enumerate()
    {
        let x = 78.0 + i as f32 * 266.0;
        view = view
            .child(copy_at(
                value.to_string(),
                52.0,
                false,
                x,
                681.0,
                240.0,
                ink,
            ))
            .child(copy_at(label, 17.0, true, x, 740.0, 256.0, muted));
    }
    // Same 21px monospaced text, padding, 343px cap and wrap boundary
    // as the incumbent canvas. An inverse chip means history, not match.
    let mut tag_x = 78.0;
    let mut tag_y = 794.0;
    for tag in sum.tags.poster(l) {
        let label = tag.label(l);
        let width = (32.0 + 12.6 * label.chars().count() as f32).min(343.0);
        if tag_x + width > 784.0 {
            tag_x = 78.0;
            tag_y += 43.0;
        }
        if tag_y > 837.0 {
            break;
        }
        let (paper, pen) = if tag.from_match() {
            (body, ink)
        } else {
            (ink, body)
        };
        view = view.child(
            row()
                .size(width, 36.0)
                .absolute(tag_x, tag_y)
                .px(16.0)
                .center_y()
                .border(1.0, ink)
                .fill(paper)
                .child(
                    text(label)
                        .w(width - 32.0)
                        .truncate()
                        .font(TextStyle::new(21.0, 600.0).family(Family::Named("IBM Plex Mono")))
                        .color(pen),
                ),
        );
        tag_x += width + 12.0;
    }
    if let Some(character) = sum.character.and_then(clean) {
        view = view.child(
            row()
                .size(600.0, 58.0)
                .absolute(918.0, 817.0)
                .center_y()
                .child(el().grow(1.0))
                .child(
                    text(character.to_uppercase())
                        .max_w(600.0)
                        .truncate()
                        .font(
                            TextStyle::new(39.0, 800.0)
                                .family(Family::Named("Barlow Condensed"))
                                .tracking(3.),
                        )
                        .color(ink),
                ),
        );
    }
    view
}

fn encode_captured_poster(pixels: &Pixels) -> Result<Vec<u8>, Error> {
    // The pinned CPU subtree capture owns straight-alpha sRGB RGBA8 already.
    // Borrow it during PNG encode and retain the same source for preview, so
    // neither the export nor display raster needs another full RGBA buffer.
    pixels
        .with_rgba(|width, height, rgba| {
            if (width, height) != (WIDTH, HEIGHT) || rgba.len() != (WIDTH * HEIGHT * 4) as usize {
                return Err(Error::Capture);
            }
            encode_png_rgba8(width, height, rgba).map_err(|_| Error::Encode)
        })
        .ok_or(Error::Capture)?
}

fn render(summary: Summary, lang: usize) -> Result<Pixels, Error> {
    let cache = ImageCache::new(Arc::new(|| {}));
    let map = map_art(&summary).map(|p| cache.load_scaled(p, WIDTH as f32, 1.0));
    let portrait = portrait_art(&summary).map(|p| cache.load_scaled(p, 1024.0, 1.0));
    let mark = cache.load_scaled(
        &include_bytes!("../../../src/renderer/assets/peaks-mark.png")[..],
        40.0,
        1.0,
    );
    let scene = Scene {
        summary,
        lang,
        backdrop: backdrop(ready(map)),
        map_outline: summary.map.and_then(clean).and_then(map_outline),
        portrait: ready(portrait).and_then(crop_portrait),
        mark: ready(Some(mark)).map(|(w, h, p)| Pixels::from_rgba(w, h, p)),
    };
    let mut runtime = Runtime::new(
        scene,
        draw,
        (WIDTH as f32, HEIGHT as f32),
        Env::new(true, 1.0),
    );
    runtime.add_static_font(
        peaks_rune::native_preview_art::PreviewArt::BarlowCondensedExtraBold.bytes(),
    );
    runtime.add_static_font(include_bytes!(
        "../../../src/renderer/assets/fonts/IBMPlexMono-Regular.ttf"
    ));
    runtime.add_static_font(include_bytes!(
        "../../../src/renderer/assets/fonts/IBMPlexMono-SemiBold.ttf"
    ));
    runtime.frame(0.0);
    runtime
        .capture_subtree_pixels(KEY)
        .map_err(|_| Error::Capture)
}

#[cfg(all(test, windows))]
pub(crate) fn test_poster_bytes() -> Vec<u8> {
    use std::sync::OnceLock;
    static PNG: OnceLock<Vec<u8>> = OnceLock::new();
    PNG.get_or_init(|| {
        prepare(&tests::FIXTURE, 1, 0, false, false)
            .unwrap()
            .disclose(0, false, false)
            .unwrap()
            .png()
            .to_vec()
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_raster_reuse_is_byte_identical_to_previous_export() {
        let captured = render(FIXTURE, 1).unwrap();
        let (width, height, bytes) = captured.to_rgba().unwrap();
        let legacy = rune::FramePixels {
            width,
            height,
            scale: 1.0,
            rgba: bytes.into(),
        };
        let old_export = legacy.to_png().unwrap();
        let new_export = encode_captured_poster(&captured).unwrap();
        assert_eq!((width, height), (1600, 900));
        assert_eq!(captured.size(), (width, height));
        assert!(
            old_export == new_export,
            "PNG payload must be byte-identical"
        );
        assert!(
            captured
                .with_rgba(|_, _, bytes| bytes == legacy.rgba.as_ref())
                .unwrap(),
            "preview must keep every full-resolution pixel"
        );
        assert!(
            matches!(
                encode_captured_poster(&Pixels::from_rgba(1, 1, vec![8, 9, 11, 255])),
                Err(Error::Capture)
            ),
            "an incomplete capture must not produce an artifact"
        );
    }

    pub(super) const FIXTURE: Summary = Summary {
        game: "VALORANT",
        result: Outcome::Win,
        map: Some("Abyss"),
        mode: "Compétition",
        score: [13, 8],
        player: Some("Demo#EUW"),
        character: Some("Omen"),
        kda: Some([24, 13, 6]),
        combat_score: Some(318),
        damage_per_round: Some(237),
        tags: Tags::EMPTY,
    };

    #[test]
    fn png_is_widescreen_and_recap_is_public() {
        let tags = Tags::project(
            &serde_json::json!({"stats":{"kills":24,"deaths":13,"roundsPlayed":21},
                   "overallStats":{"matchesPlayed":5,"wins":4}}),
        );
        let draft = prepare(&Summary { tags, ..FIXTURE }, 1, 7, false, false).unwrap();
        let image = draft.disclose(7, false, false).unwrap();
        assert_eq!(&image.png()[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&image.png()[12..16], b"IHDR");
        assert_eq!(&image.png()[16..24], &[0, 0, 6, 64, 0, 0, 3, 132]);
        assert_eq!(image.pixels().size(), (1600, 900));
        assert_eq!(image.filename, "peaks-valorant-abyss-win.png");
        assert!(image.caption.contains("Victoire sur Abyss"));
        assert!(!image.caption.contains("Demo#EUW"));
        let rgba = image.pixels().rgba();
        assert!(rgba.chunks_exact(4).all(|p| p[3] == 255));
        assert!(
            rgba.chunks_exact(4)
                .filter(|p| p[..3] == [255, 255, 255])
                .count()
                > 100,
            "poster must have visibly rasterized white lettering"
        );
        let p = |x: usize, y: usize| {
            &rgba[(y * WIDTH as usize + x) * 4..(y * WIDTH as usize + x) * 4 + 3]
        };
        assert_ne!(p(100, 50), p(1020, 620), "right side must contain artwork");
    }

    #[test]
    fn public_export_blocks_stale_or_private_drafts_and_only_simulates() {
        assert!(matches!(
            prepare(&FIXTURE, 0, 5, true, false),
            Err(Error::Locked)
        ));
        assert_eq!(public_summary(FIXTURE, 1, true).player, Some("Joueur 1"));
        assert_eq!(public_summary(FIXTURE, 1, false).player, Some("Demo#EUW"));
        assert_eq!(
            public_summary(
                Summary {
                    player: None,
                    ..FIXTURE
                },
                1,
                true
            )
            .player,
            None
        );
        let fake = |streamer| Draft {
            generation: 5,
            streamer,
            artifact: Artifact {
                filename: "test.png".into(),
                caption: String::new(),
                png: Arc::from([]),
                pixels: Pixels::new(),
            },
        };
        let draft = fake(false);
        let mut sink = PreviewSink::default();
        assert_eq!(
            sink.simulate(&draft, Action::SaveImage, 6, false, false),
            Err(Error::Stale)
        );
        assert_eq!(
            sink.simulate(&draft, Action::Share, 5, false, true),
            Err(Error::Streamer)
        );
        assert_eq!(
            sink.simulate(&draft, Action::CopyImage, 5, true, false),
            Err(Error::Locked)
        );
        assert_eq!(sink.last, None);
        for action in [Action::CopyImage, Action::SaveImage, Action::Share] {
            sink.simulate(&draft, action, 5, false, false).unwrap();
            assert_eq!(sink.last, Some(action));
        }
        let masked = fake(true);
        assert!(matches!(
            masked.disclose(5, false, false),
            Err(Error::Streamer)
        ));
        assert!(matches!(masked.disclose(6, false, true), Err(Error::Stale)));
        sink.simulate(&masked, Action::Share, 5, false, true)
            .unwrap();
    }

    #[test]
    fn summary_does_not_infer_verdict() {
        let s = Summary {
            result: Outcome::Loss,
            score: [7, 6],
            map: Some("../Lotus / ?"),
            ..FIXTURE
        };
        assert!(caption(&s, 0).starts_with("Defeat"));
        assert_eq!(filename(&s), "peaks-valorant-lotus-loss.png");
        assert_eq!(Outcome::Draw.label(1), "Nul");
    }
}
