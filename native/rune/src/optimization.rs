//! Daily VALORANT tab. Only Save can publish a draft to the supervisor.
use super::{Locale, ReadSurface, optimization_preview, settings_view::rule};
use crate::{
    native_account_grid::artwork,
    native_lucide::{Glyph as G, icon},
    native_ui::{WORKSPACE_BODY, selected_action_chrome, workspace_heading},
    optimization_settings::{
        CAPS, GRAPHICS, Kind, RENDERING, Setting, Snapshot, Status, apply_preset, nearest,
    },
    product_bridge::{MatchGame, dev::Action},
    theme as t,
};
use rune::{
    Cursor, El, Phase, ScrollSpec, TextEdit, Tx, col, el, row, text, text_input, tok::TextStyle,
};
use serde_json::{Value, json};

pub(super) const ENTRY: &str = "product-nav-optimization";
pub(super) const HEADING: &str = "optimization-heading";

pub(super) fn title(l: Locale) -> &'static str {
    l.text(["Optimization", "Optimisation", "최적화"])
}

#[derive(Default)]
pub(super) struct Editor {
    snapshot: Snapshot,
    selected: usize,
    draft: Value,
    sync: bool,
    picker: bool,
    advanced: bool,
    fps: [TextEdit; 4],
    drag_start: Option<Value>,
    next_check: f64,
}

impl Editor {
    fn before(&self) -> &Value {
        self.snapshot
            .profiles
            .get(self.selected)
            .and_then(Option::as_ref)
            .unwrap_or(&Value::Null)
    }

    fn reset(&mut self, index: usize) {
        self.selected = index;
        self.draft = self.before().clone();
        self.sync = self.snapshot.sync;
        self.picker = false;
        self.drag_start = None;
        self.fps = std::array::from_fn(|i| {
            TextEdit::new(
                &self.draft[CAPS[i].1]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
            )
        });
    }

    fn values(&self) -> Option<Value> {
        let mut v = self.draft.clone();
        for (i, (toggle, key, min)) in CAPS.iter().enumerate() {
            let input = &self.fps[i].text;
            if input.is_empty()
                && self.before()[key].is_null()
                && !(v[toggle.key] == 1 && self.before()[toggle.key] != 1)
            {
                continue;
            }
            let n = input
                .parse::<u16>()
                .ok()
                .filter(|n| (*min..=1000).contains(n))?;
            v[key] = json!(n);
        }
        Some(v)
    }

    fn dirty(&self) -> bool {
        self.sync != self.snapshot.sync || self.values().as_ref() != Some(self.before())
    }

    fn targets(&self) -> usize {
        self.snapshot.profiles.iter().flatten().count()
    }

    fn save_values(&self) -> Option<Value> {
        if self.snapshot.revision.is_empty() || self.snapshot.status == Status::Stale {
            return None;
        }
        if !self.sync
            && self.snapshot.sync
            && self.draft.is_null()
            && !self.snapshot.profiles.is_empty()
        {
            return Some(json!({}));
        }
        if !self.dirty() && !(self.sync && self.snapshot.outdated) {
            return None;
        }
        let mut values = self.values()?;
        let map = values.as_object_mut()?;
        if self.sync {
            if map.is_empty() {
                return None;
            }
        } else {
            map.retain(|key, value| self.before()[key] != *value);
        }
        Some(values)
    }
}

pub(super) fn complete(s: &mut ReadSurface) {
    if !s.reader.on_optimization() {
        s.optimization = Default::default();
        return;
    }
    let Some(snapshot) = s.reader.desktop().and_then(|d| d.optimization.as_ref()) else {
        if s.optimization.snapshot.revision.is_empty() {
            s.optimization.snapshot.status = Status::Failed;
        }
        return;
    };
    if !matches!(snapshot.status, Status::Ready | Status::Saved) {
        s.optimization.snapshot.status = snapshot.status;
        return;
    }
    if snapshot.windows_only && snapshot.revision == s.optimization.snapshot.revision {
        s.optimization
            .snapshot
            .windows
            .clone_from(&snapshot.windows);
        s.optimization.snapshot.windows_failed = snapshot.windows_failed;
        return;
    }
    let preferred = if s.optimization.snapshot.revision.is_empty() {
        s.reader.dev_account(None).map(|a| a.0)
    } else {
        Some(s.optimization.selected)
    };
    let index = preferred
        .filter(|i| snapshot.profiles.get(*i).is_some_and(Option::is_some))
        .or_else(|| snapshot.profiles.iter().position(Option::is_some))
        .unwrap_or_default();
    s.optimization.snapshot = snapshot.clone();
    s.optimization.reset(index);
    s.optimization_preview.reset();
}

fn save(s: &mut ReadSurface) {
    let e = &s.optimization;
    if let Some(values) = e.save_values()
        && s.reader.on_optimization()
        && s.reader.dev_action(Action::SaveOptimization {
            index: e.selected,
            revision: e.snapshot.revision.clone(),
            sync: e.sync,
            values,
        })
    {
        s.dispatch_if_bound();
    }
}

fn discard(s: &mut ReadSurface) {
    s.optimization.reset(s.optimization.selected);
    s.optimization_preview.reset();
    if s.optimization.snapshot.status != Status::Stale {
        s.optimization.snapshot.status = Status::Ready;
    }
}

fn label(value: impl Into<String>, size: f32, weight: f32) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).family(WORKSPACE_BODY))
        .color(t::primary())
}
fn hint(value: impl Into<String>) -> El {
    label(value, 12., 450.).color(t::secondary()).wrap()
}
fn control(key: impl Into<String>, name: &str, enabled: bool) -> El {
    row()
        .key(key.into())
        .label(name.to_owned())
        .role("button")
        .focusable(enabled)
        .press_on_return()
        .aria_disabled(!enabled)
        .center()
        .h(36.)
        .px(12.)
        .gap(8.)
        .radius(8.)
        .fill(t::muted())
        .hover_fill(if enabled { t::card() } else { t::muted() })
}
fn account_name(s: &ReadSurface, i: usize) -> String {
    s.reader
        .dev_account(Some(i))
        .and_then(|(_, card, _)| card.title().map(str::to_owned))
        .unwrap_or_else(|| format!("{} {}", s.locale.text(["Account", "Compte", "계정"]), i + 1))
}

fn header(s: &ReadSurface) -> El {
    let l = s.locale;
    let e = &s.optimization;
    let can_pick = !s.reader.loading() && !e.dirty();
    let mut line = row()
        .w_full()
        .center_y()
        .gap(8.)
        .h(44.)
        .child(artwork(s.portraits.mark(MatchGame::Valorant), 28., "V"))
        .child(
            workspace_heading(title(l), 24., 680.)
                .key(HEADING)
                .role("heading")
                .focusable(true)
                .tab_index(-1),
        )
        .child(label("VALORANT", 11., 700.).color(t::valorant()))
        .child(el().grow(1.));
    if !e.snapshot.profiles.is_empty() {
        let name = account_name(s, e.selected);
        let mut pick = control("optimization-account", &name, can_pick)
            .child(icon(G::UserRound, 16., t::secondary()))
            .child(label(&name, 13., 550.).max_w(180.).truncate_fade())
            .child(icon(G::ChevronDown, 16., t::secondary()));
        if can_pick {
            pick = pick.on_press(|s: &mut ReadSurface| s.optimization.picker = true);
        } else {
            pick = pick.help(l.text([
                "Save or discard changes to switch accounts",
                "Enregistre ou annule les modifications pour changer de compte",
                "계정을 바꾸려면 저장하거나 취소하세요",
            ]));
        }
        line = line.child(pick);
    }
    let name = l.text([
        "Reload game files",
        "Relire les fichiers du jeu",
        "게임 파일 새로 고침",
    ]);
    let mut refresh = control("optimization-reload", name, can_pick)
        .w(36.)
        .px(0.)
        .help(name)
        .child(icon(
            G::RefreshCw,
            16.,
            if can_pick {
                t::primary()
            } else {
                t::secondary()
            },
        ));
    if can_pick {
        refresh = refresh.on_press(|s: &mut ReadSurface| {
            if s.reader.dev_action(Action::ReadOptimization) {
                s.dispatch_if_bound();
            }
        });
    }
    line.child(refresh)
}

pub(super) fn picker_open(s: &ReadSurface) -> bool {
    s.reader.on_optimization() && s.optimization.picker
}

pub(super) fn account_picker(s: &ReadSurface) -> Option<El> {
    if !s.reader.on_optimization() || !s.optimization.picker {
        return None;
    }
    let l = s.locale;
    let title = l.text([
        "Choose a VALORANT account",
        "Choisir un compte VALORANT",
        "발로란트 계정 선택",
    ]);
    let close = l.text(["Close", "Fermer", "닫기"]);
    let mut list = col().w_full().min_h(0.).max_h(420.).scroll(ScrollSpec {
        stick_bottom: false,
    });
    for (i, profile) in s.optimization.snapshot.profiles.iter().enumerate() {
        let name = account_name(s, i);
        let mut item = row()
            .key(format!("optimization-account-{i}"))
            .role("button")
            .label(name.clone())
            .w_full()
            .px(12.)
            .gap(8.)
            .center_y()
            .h(40.)
            .radius(8.)
            .focusable(profile.is_some())
            .aria_disabled(profile.is_none())
            .press_on_return()
            .child(label(name, 14., 550.).truncate_fade().min_w(0.).grow(1.));
        if profile.is_some() {
            if i == s.optimization.selected {
                item = item.child(icon(G::Check, 18., t::valorant()));
            }
            item = item
                .hover_fill(t::muted())
                .on_press(move |s: &mut ReadSurface| {
                    s.optimization.reset(i);
                    s.optimization.snapshot.status = Status::Ready;
                    s.optimization_preview.reset();
                });
        } else {
            item = item.child(hint(l.text([
                "No local profile",
                "Profil local indisponible",
                "로컬 프로필 없음",
            ])));
        }
        list = list.child(item);
    }
    let dismiss = |s: &mut ReadSurface, _: &mut Tx| s.optimization.picker = false;
    let dialog = col()
        .key("optimization-accounts")
        .role("dialog")
        .label(title)
        .modal_tx(true, dismiss)
        .w_full()
        .max_w(440.)
        .min_h(0.)
        .gap(12.)
        .px(16.)
        .py(16.)
        .radius(16.)
        .fill(t::surface())
        .border(1., t::edge())
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(label(title, 16., 620.))
                .child(
                    control("optimization-account-close", close, true)
                        .child(icon(G::X, 16., t::primary()))
                        .on_press(dismiss),
                ),
        )
        .child(list);
    Some(
        col()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(16.)
            .py(16.)
            .fill(t::body().alpha(0.75))
            .child(dialog),
    )
}

fn presets(s: &ReadSurface) -> El {
    let e = &s.optimization;
    let l = s.locale;
    let (index, exact) = nearest(&e.draft);
    let stops = [
        l.text(["Performance", "Performance", "성능"]),
        l.text(["Competitive", "Compétitif", "경쟁"]),
        l.text(["Balanced", "Équilibré", "균형"]),
        l.text(["Detailed", "Détaillé", "디테일"]),
        l.text(["Quality", "Qualité", "품질"]),
    ];
    let name = l.text([
        "Performance to quality",
        "De performance à qualité",
        "성능에서 품질까지",
    ]);
    let mut track = el()
        .w_full()
        .h(28.)
        .key("optimization-preset")
        .role("slider")
        .label(name)
        .range_value(index as f64, 0., 4.)
        .range_step(1.)
        .focus_ring(2., 2., t::accent())
        .cursor(Cursor::ResizeEw)
        .hit()
        .claims_drag_axis(true)
        .on_drag(|s: &mut ReadSurface, d, _| {
            if s.reader.loading() {
                return;
            }
            let e = &mut s.optimization;
            if d.phase == Phase::Down {
                e.drag_start = Some(e.draft.clone());
            }
            if d.cancelled() {
                if let Some(original) = e.drag_start.take() {
                    e.draft = original;
                }
            } else {
                let stop = (4. * d.x / d.w.max(1.)).round().clamp(0., 4.) as usize;
                apply_preset(&mut e.draft, stop);
            }
        })
        .on_step(|s: &mut ReadSurface, delta, _| {
            if !s.reader.loading() {
                let next = (nearest(&s.optimization.draft).0 as i32 + delta).clamp(0, 4) as usize;
                apply_preset(&mut s.optimization.draft, next);
            }
        })
        .on_step_limit(|s: &mut ReadSurface, end, _| {
            if !s.reader.loading() {
                apply_preset(&mut s.optimization.draft, if end { 4 } else { 0 });
            }
        })
        .on_set_value(|s: &mut ReadSurface, v, _| {
            if !s.reader.loading() {
                apply_preset(&mut s.optimization.draft, v.round().clamp(0., 4.) as usize);
            }
        })
        .child(
            el().absolute(0., 12.)
                .w_full()
                .h(4.)
                .radius(2.)
                .fill(t::primary().alpha(0.22)),
        )
        .child(
            el().absolute(0., 12.)
                .w_frac(index as f32 / 4.)
                .h(4.)
                .radius(2.)
                .fill(t::valorant()),
        );
    for i in 0..5 {
        let selected = i == index;
        let size = if selected { 18. } else { 8. };
        track = track.child(
            el().absolute_frac(i as f32 / 4., 0.5)
                .ml(-size / 2.)
                .mt(-size / 2.)
                .size(size, size)
                .radius(size / 2.)
                .fill(if selected {
                    t::primary()
                } else if i < index {
                    t::valorant()
                } else {
                    t::secondary()
                })
                .border(if selected { 4. } else { 0. }, t::valorant()),
        );
    }
    let mut names = row().w_full().h(24.).justify_between().center_y();
    for (i, stop) in stops.iter().enumerate() {
        let button = if (1..=3).contains(&i) {
            row().absolute_frac(i as f32 / 4., 0.).w(112.).ml(-56.)
        } else {
            row()
        };
        names = names.child(
            button
                .key(format!("optimization-preset-{i}"))
                .role("button")
                .label(*stop)
                .focusable(true)
                .press_on_return()
                .h(24.)
                .center()
                .gap(6.)
                .child(label(*stop, 13., 600.).color(if exact && i == index {
                    t::valorant()
                } else {
                    t::primary()
                }))
                .on_press(move |s: &mut ReadSurface| {
                    if !s.reader.loading() {
                        apply_preset(&mut s.optimization.draft, i);
                    }
                }),
        );
    }
    let summary = if exact {
        [
            l.text([
                "Low graphics with visual effects off",
                "Graphismes bas, effets visuels désactivés",
                "낮은 그래픽과 시각 효과 끄기",
            ]),
            l.text([
                "Low detail, smoother edges and 4× filtering",
                "Détails bas, contours lissés et filtrage 4×",
                "낮은 디테일, 부드러운 윤곽선과 4배 필터링",
            ]),
            l.text([
                "Medium graphics, clearer textures and reduced effects",
                "Graphismes moyens, textures plus nettes et effets réduits",
                "중간 그래픽, 선명한 텍스처와 효과 감소",
            ]),
            l.text([
                "High textures, bloom and shadows",
                "Textures élevées, flou lumineux et ombres",
                "높은 텍스처, 블룸 및 그림자",
            ]),
            l.text([
                "High graphics, 16× filtering and full effects",
                "Graphismes élevés, filtrage 16× et tous les effets",
                "높은 그래픽, 16배 필터링 및 모든 효과",
            ]),
        ][index]
    } else {
        l.text(["Custom graphics", "Graphismes personnalisés", "사용자 설정"])
    };
    col()
        .w_full()
        .gap(4.)
        .child(
            row()
                .center_y()
                .gap(8.)
                .child(icon(G::Zap, 16., t::valorant()))
                .child(label(summary, 14., 600.).wrap()),
        )
        .child(col().w_full().px(10.).child(track))
        .child(names)
}

fn choice(l: Locale, kind: Kind, n: u16) -> String {
    match kind {
        Kind::Quality => l
            .text(
                [
                    ["Low", "Faible", "낮음"],
                    ["Medium", "Moyen", "중간"],
                    ["High", "Élevé", "높음"],
                ][n as usize],
            )
            .into(),
        Kind::Filtering => format!("{n}×"),
        Kind::AntiAliasing if n != 0 => format!("MSAA {n}×"),
        Kind::Reflex if n == 2 => l.text(["On + Boost", "Avec Boost", "켜기 + 부스트"]).into(),
        _ => if n == 0 {
            l.text(["Off", "Non", "끄기"])
        } else {
            l.text(["On", "Oui", "켜기"])
        }
        .into(),
    }
}

fn setting_row(s: &ReadSurface, setting: &'static Setting, cap: Option<usize>) -> El {
    let l = s.locale;
    let e = &s.optimization;
    let key = setting.key;
    let name = l.text(setting.name);
    let initial = e.before()[key].as_u64();
    let previous_fps = cap.and_then(|i| e.before()[CAPS[i].1].as_u64());
    let changed = e.before()[key] != e.draft[key]
        || cap.is_some_and(|i| {
            let input = &e.fps[i].text;
            (!input.is_empty() || previous_fps.is_some())
                && (input.parse::<u64>().ok() != previous_fps || previous_fps.is_none())
        });
    let mut heading = col()
        .min_w(0.)
        .grow(1.)
        .gap(2.)
        .child(label(name, 14., 540.).wrap());
    if initial.is_none() || changed {
        let mut saved = initial
            .map(|n| choice(l, setting.kind, n as u16))
            .unwrap_or_else(|| {
                l.text(["Game default", "Par défaut", "게임 기본값"])
                    .to_string()
            });
        if let Some(n) = previous_fps {
            saved.push_str(&format!("  {n} FPS"));
        }
        heading = heading.child(hint(if changed {
            format!("{}  {}", l.text(["Before", "Avant", "변경 전"]), saved)
        } else {
            saved
        }));
    }
    let mut line = row().w_full().min_h(48.).center_y().gap(12.).child(heading);
    if changed && !s.reader.loading() {
        let undo = l.text([
            "Revert this setting",
            "Rétablir ce réglage",
            "이 설정 되돌리기",
        ]);
        line = line.child(
            control(format!("optimization-undo-{key}"), undo, true)
                .w(30.)
                .h(30.)
                .px(0.)
                .help(undo)
                .fill(t::surface())
                .hover_fill(t::muted())
                .child(icon(G::RotateCcw, 16., t::secondary()))
                .on_press(move |s: &mut ReadSurface| {
                    let e = &mut s.optimization;
                    if let Some(n) = initial {
                        e.draft[key] = json!(n);
                    } else if let Some(map) = e.draft.as_object_mut() {
                        map.remove(key);
                    }
                    if let Some(i) = cap {
                        e.fps[i] =
                            TextEdit::new(&previous_fps.map(|n| n.to_string()).unwrap_or_default());
                    }
                }),
        );
    }
    if let Some(i) = cap {
        let (_, id, min) = CAPS[i];
        let field = &e.fps[i];
        let limits = format!("{min}–1000");
        let input = text_input(field, TextStyle::new(13., 600.))
            .key(format!("optimization-{id}"))
            .single_line()
            .max_len(4)
            .label(format!("{name} FPS"))
            .placeholder(&limits, t::secondary())
            .w(84.)
            .h(32.)
            .px(8.)
            .py(7.)
            .radius(6.)
            .fill(t::body())
            .color(t::primary())
            .border(1., t::edge())
            .focus_border(t::valorant())
            .on_edit(move |s: &mut ReadSurface| &mut s.optimization.fps[i]);
        line = line.child(input).child(hint("FPS"));
    }
    let mut buttons = row().center_y().gap(4.);
    for &v in setting.kind.choices() {
        let selected = e.draft[key] == v;
        let option = choice(l, setting.kind, v);
        let mut item = selected_action_chrome(selected)
            .key(format!("optimization-{key}-{v}"))
            .role("radio")
            .checked(selected)
            .label(format!("{name} {option}"))
            .h(30.)
            .min_w(46.)
            .px(10.)
            .child(label(option, 12., 600.).color(t::selected_foreground(selected)));
        if !s.reader.loading() {
            item = item.on_press(move |s: &mut ReadSurface| {
                s.optimization.draft[key] = json!(v);
            });
        }
        buttons = buttons.child(item);
    }
    line.child(buttons.role("radiogroup").label(name))
}

fn group_title(name: &str) -> El {
    label(name, 15., 650.).color(t::primary()).mt(16.)
}
fn advanced(s: &ReadSurface) -> El {
    let e = &s.optimization;
    let l = s.locale;
    let name = l.text(["Advanced", "Paramètres avancés", "고급 설정"]);
    let mut area = col().w_full().gap(4.).child(
        row()
            .w_full()
            .key("optimization-advanced")
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .h(44.)
            .gap(12.)
            .center_y()
            .child(icon(G::Settings2, 18., t::secondary()))
            .child(label(name, 15., 600.).grow(1.))
            .child(icon(
                if e.advanced {
                    G::ChevronUp
                } else {
                    G::ChevronDown
                },
                18.,
                t::primary(),
            ))
            .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                s.optimization.advanced = !s.optimization.advanced;
                tx.scroll_to_instant(
                    "optimization-scroll",
                    0.,
                    if s.optimization.advanced { 148. } else { 0. },
                );
                tx.instant();
            }),
    );
    if !e.advanced {
        return area;
    }
    area = area.child(group_title(l.text([
        "Graphics quality",
        "Qualité graphique",
        "그래픽 품질",
    ])));
    for field in GRAPHICS {
        area = area.child(setting_row(s, field, None)).child(rule());
    }
    area=area.child(group_title(l.text(["Rendering and latency","Rendu et latence","렌더링 및 지연 시간"])))
        .child(hint(l.text(["Riot recommends 8 CPU threads, 8 GB RAM and 2 GB VRAM for multithreaded rendering. Reflex needs a compatible NVIDIA GPU.",
            "Pour le rendu multithread, Riot recommande 8 processeurs logiques, 8 Go de RAM et 2 Go de mémoire vidéo. Reflex nécessite un GPU NVIDIA compatible.",
            "Riot 권장 사양은 CPU 스레드 8개, RAM 8GB, VRAM 2GB입니다. Reflex는 호환 NVIDIA GPU가 필요합니다."])));
    for field in RENDERING {
        area = area.child(setting_row(s, field, None)).child(rule());
    }
    area = area
        .child(group_title(l.text([
            "Frame rate limits",
            "Limites d’IPS",
            "FPS 제한",
        ])))
        .child(hint(l.text([
            "Enter a frame rate and turn the limit on to use it.",
            "Saisis une fréquence et active la limite pour l’utiliser.",
            "프레임 속도를 입력하고 제한을 켜세요.",
        ])));
    for (i, (toggle, _, _)) in CAPS.iter().enumerate() {
        area = area.child(setting_row(s, toggle, Some(i))).child(rule());
    }
    area
}

fn sync_row(s: &ReadSurface) -> El {
    let l = s.locale;
    let e = &s.optimization;
    let name = l.text([
        "Sync across all accounts",
        "Synchroniser tous les comptes",
        "모든 계정 동기화",
    ]);
    let scope = format!(
        "{} / {} {}",
        e.targets(),
        e.snapshot.profiles.len(),
        l.text([
            "local profiles available",
            "profils locaux disponibles",
            "로컬 프로필 사용 가능"
        ])
    );
    let note = if e.sync {
        l.text(["Save copies these settings to every available profile. Rune reapplies them at launch.","Enregistre ces réglages sur chaque profil disponible. Rune les réapplique au lancement.","사용 가능한 모든 프로필에 저장하고 Rune에서 실행할 때 다시 적용합니다."])
    } else {
        l.text([
            "Only the selected account will change.",
            "Seul le compte sélectionné sera modifié.",
            "선택한 계정에만 적용됩니다.",
        ])
    };
    let mut toggle = row()
        .key("optimization-sync")
        .role("switch")
        .label(name)
        .checked(e.sync)
        .size(40., 24.)
        .radius(12.)
        .center_y()
        .px(4.)
        .focusable(true)
        .press_on_return()
        .fill(if e.sync {
            t::valorant()
        } else {
            t::primary().alpha(0.25)
        })
        .child(el().w(if e.sync { 16. } else { 0. }))
        .child(
            el().size(16., 16.)
                .radius(8.)
                .fill(if e.sync { t::body() } else { t::primary() }),
        );
    if !s.reader.loading() {
        toggle = toggle.on_press(|s: &mut ReadSurface| s.optimization.sync = !s.optimization.sync);
    }
    row()
        .w_full()
        .center_y()
        .py(8.)
        .gap(12.)
        .child(icon(G::UsersRound, 18., t::secondary()))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(
                    row()
                        .center_y()
                        .gap(12.)
                        .child(label(name, 14., 600.))
                        .child(hint(scope)),
                )
                .child(hint(note)),
        )
        .child(toggle)
}

fn message(s: &ReadSurface) -> String {
    let l = s.locale;
    let e = &s.optimization;
    if s.reader.loading() {
        return l
            .text([
                "Checking game files…",
                "Vérification des fichiers…",
                "게임 파일 확인 중…",
            ])
            .into();
    }
    if e.values().is_none() {
        return l
            .text([
                "Check the FPS limits in Advanced.",
                "Vérifie les limites d’IPS dans les paramètres avancés.",
                "고급 설정에서 FPS 제한을 확인하세요.",
            ])
            .into();
    }
    match e.snapshot.status {
        Status::Running => l
            .text([
                "Close VALORANT, then save again.",
                "Ferme VALORANT puis enregistre à nouveau.",
                "발로란트를 종료한 후 다시 저장하세요.",
            ])
            .into(),
        Status::Stale => l
            .text([
                "Profiles changed. Discard and reload before saving.",
                "Profils modifiés. Annule les modifications puis recharge les fichiers.",
                "프로필이 변경되었습니다. 취소하고 다시 불러오세요.",
            ])
            .into(),
        Status::Failed => l
            .text([
                "Check file access and reload. Backups are in Peaks/Rune/Backups/VALORANT.",
                "Vérifie les droits et recharge. Sauvegardes dans Peaks/Rune/Backups/VALORANT.",
                "파일 권한을 확인하고 다시 불러오세요. 백업 폴더 Peaks/Rune/Backups/VALORANT",
            ])
            .into(),
        _ if e.dirty() => l
            .text([
                "Unsaved changes",
                "Modifications non enregistrées",
                "저장하지 않은 변경 사항",
            ])
            .into(),
        Status::Saved if e.snapshot.applied == 0 => l
            .text([
                "Sync turned off",
                "Synchronisation désactivée",
                "동기화 꺼짐",
            ])
            .into(),
        Status::Saved => format!(
            "{}  {}",
            l.text([
                "Profiles saved and verified",
                "Profils enregistrés et vérifiés",
                "저장 및 확인한 프로필 수"
            ]),
            e.snapshot.applied
        ),
        _ if e.snapshot.outdated => l
            .text([
                "Profiles differ. Save to sync from this account.",
                "Les profils diffèrent. Enregistre pour les synchroniser depuis ce compte.",
                "프로필이 다릅니다. 저장하면 이 계정에서 동기화합니다.",
            ])
            .into(),
        _ if e.snapshot.unreadable > 0 => l
            .text([
                "Some profiles could not be read.",
                "Certains profils sont illisibles.",
                "일부 프로필을 읽을 수 없습니다.",
            ])
            .into(),
        _ => l
            .text([
                "Close VALORANT before saving. Rune backs up changed files.",
                "Ferme VALORANT avant d’enregistrer. Rune sauvegarde les fichiers modifiés.",
                "저장하기 전에 발로란트를 종료하세요. 변경된 파일은 백업됩니다.",
            ])
            .into(),
    }
}

fn footer(s: &ReadSurface) -> El {
    let e = &s.optimization;
    let l = s.locale;
    let dirty = e.dirty();
    let enabled = !s.reader.loading() && e.save_values().is_some();
    let name = l.text(["Save", "Enregistrer", "저장"]);
    let mut save_button = selected_action_chrome(enabled)
        .key("optimization-save")
        .label(name)
        .px(20.)
        .h(36.)
        .gap(8.)
        .focusable(enabled)
        .aria_disabled(!enabled)
        .child(icon(
            G::Check,
            16.,
            if enabled { t::body() } else { t::secondary() },
        ))
        .child(label(name, 14., 620.).color(if enabled { t::body() } else { t::secondary() }));
    if enabled {
        save_button = save_button.on_press(save);
    }
    let mut line = row().w_full().min_h(48.).center_y().gap(12.).child(
        hint(message(s))
            .key("optimization-status")
            .role("status")
            .min_w(0.)
            .grow(1.),
    );
    if dirty && !s.reader.loading() {
        let discard_name = l.text(["Discard", "Annuler", "취소"]);
        line = line.child(
            control("optimization-discard", discard_name, true)
                .child(label(discard_name, 13., 550.))
                .on_press(discard),
        );
    }
    line.child(save_button)
}

fn scene_selector(s: &ReadSurface, same_capture: bool) -> El {
    let l = s.locale;
    let map = s.optimization_preview.scene();
    let map_key = match map {
        optimization_preview::Scene::Haven => "optimization-scene-haven",
        optimization_preview::Scene::Range => "optimization-scene-range",
    };
    let next = l.text(["Switch map", "Changer de carte", "맵 전환"]);
    let note = if same_capture {
        l.text([
            "Both settings use the same reference shot.",
            "Les deux réglages utilisent la même capture.",
            "두 설정에 같은 참고 이미지가 사용됩니다.",
        ])
    } else {
        l.text([
            "In-game captures at the closest available settings",
            "Captures en jeu avec les réglages les plus proches",
            "가장 가까운 설정으로 촬영한 게임 화면",
        ])
    };
    row()
        .w_full()
        .gap(12.)
        .center_y()
        .child(
            control(
                "optimization-scene",
                &format!("{next}, {}", map.name(l)),
                true,
            )
            .help(next)
            .h(28.)
            .px(8.)
            .child(icon(G::Map, 15., t::secondary()))
            .child(label(map.name(l), 13., 550.).key(map_key))
            .child(icon(G::ChevronRight, 14., t::secondary()))
            .on_press(|s: &mut ReadSurface| s.optimization_preview.change_scene()),
        )
        .child(hint(note).min_w(0.).grow(1.))
        .child(hint(map.credit()))
}

pub(super) fn poll(s: &mut ReadSurface, now: f64, tx: &mut Tx) {
    if !s.reader.on_optimization() || s.optimization.snapshot.revision.is_empty() {
        return;
    }
    if now >= s.optimization.next_check {
        if s.optimization.next_check > 0. && s.optimization.snapshot.status != Status::Stale {
            windows_setting(s, "check");
        }
        s.optimization.next_check = now + 15.;
    }
    tx.wake_at(s.optimization.next_check);
}

fn windows_setting(s: &mut ReadSurface, key: &'static str) {
    if s.reader.on_optimization()
        && !s.reader.loading()
        && s.reader.dev_action(Action::WindowsSetting {
            revision: s.optimization.snapshot.revision.clone(),
            key,
        })
    {
        s.dispatch_if_bound();
    }
}

fn windows_options(s: &ReadSurface, mut content: El) -> El {
    let l = s.locale;
    let snapshot = &s.optimization.snapshot;
    if snapshot.windows_failed {
        content = content.child(hint(l.text([
            "Windows change could not be verified.",
            "La modification Windows n’a pas pu être vérifiée.",
            "Windows 변경을 확인할 수 없습니다.",
        ])));
    }
    if snapshot.windows.is_empty() {
        return content;
    }
    content = content.child(rule()).child(group_title("Windows"));
    for &key in &snapshot.windows {
        let game = match key {
            "valorant" => "VALORANT",
            "league" => "League of Legends",
            "tft" => "Teamfight Tactics",
            _ => "",
        };
        let (title, info) = match key {
            "gameMode" => (
                l.text(["Enable Game Mode", "Activer le mode Jeu", "게임 모드 켜기"])
                    .to_owned(),
                l.text([
                    "Applies to all games on this Windows account.",
                    "Pour tous les jeux de ce compte Windows.",
                    "이 Windows 계정의 모든 게임에 적용됩니다.",
                ]),
            ),
            "capture" => (
                l.text([
                    "Disable background recording",
                    "Désactiver la capture en arrière-plan",
                    "백그라운드 녹화 끄기",
                ])
                .to_owned(),
                l.text([
                    "Turns off retroactive Game Bar clips for all games.",
                    "Désactive les extraits rétroactifs de la Game Bar pour tous les jeux.",
                    "모든 게임에서 Game Bar의 이전 장면 녹화를 끕니다.",
                ]),
            ),
            _ => (
                format!(
                    "{game}   {}",
                    l.text([
                        "High performance GPU",
                        "GPU haute performance",
                        "고성능 GPU"
                    ])
                ),
                l.text([
                    "Applies to the game executable at next launch.",
                    "Appliqué à l’exécutable du jeu au prochain lancement.",
                    "다음 실행부터 게임 실행 파일에 적용됩니다.",
                ]),
            ),
        };
        let apply = l.text(["Apply", "Appliquer", "적용"]);
        let enabled = !s.reader.loading() && snapshot.status != Status::Stale;
        let mut button = control(
            format!("optimization-windows-{key}"),
            &format!("{apply} {title}"),
            enabled,
        )
        .child(label(apply, 13., 600.));
        if enabled {
            button = button.on_press(move |s: &mut ReadSurface| windows_setting(s, key));
        }
        content = content.child(
            row()
                .w_full()
                .gap(12.)
                .center_y()
                .py(4.)
                .child(
                    col()
                        .grow(1.)
                        .min_w(0.)
                        .gap(3.)
                        .child(label(title, 14., 600.).wrap())
                        .child(hint(info)),
                )
                .child(button),
        );
    }
    content
}

pub(super) fn view(s: &ReadSurface, width: f32, height: f32) -> El {
    let l = s.locale;
    let e = &s.optimization;
    let panel_width = 1080.;
    let gutter = 20.;
    let image_width = (width.min(panel_width) - gutter * 2.).max(1.);
    let available = if width >= 720. && height >= 580. {
        height - 490.
    } else {
        height - 546.
    };
    let image_height = if e.advanced {
        (height * 0.235).min(available)
    } else {
        available
    }
    .clamp(96., 416.);
    let (image, same_capture) = optimization_preview::view(
        s,
        e.before(),
        &e.draft,
        e.dirty(),
        (image_width, image_height),
    );
    let mut content = col().w_full().gap(8.).pb(8.);
    if e.draft.is_object() {
        content = content
            .child(presets(s))
            .child(rule())
            .child(sync_row(s))
            .child(rule())
            .child(advanced(s));
    } else if !s.reader.loading() {
        content=content.child(label(l.text(["No local VALORANT profile available","Aucun profil VALORANT local disponible","사용 가능한 로컬 발로란트 프로필이 없습니다"]),16.,600.).wrap())
            .child(hint(l.text(["Launch VALORANT once on a Rune account, exit the game and reload here.",
                "Lance VALORANT une fois avec un compte Rune, quitte le jeu puis recharge cette page.",
                "Rune 계정으로 발로란트를 한 번 실행하고 게임을 종료한 후 다시 불러오세요."])));
        if e.snapshot.sync && !e.snapshot.profiles.is_empty() {
            content = content.child(sync_row(s));
        }
    }
    let content = windows_options(s, content);
    let scroll = col()
        .key("optimization-scroll")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content);
    let panel = col()
        .key("optimization-page")
        .w_full()
        .max_w(panel_width)
        .h_full()
        .gap(8.)
        .px(gutter)
        .py(12.)
        .fill(t::surface())
        .radius(16.)
        .border(1., t::edge())
        .child(header(s))
        .child(image)
        .child(scene_selector(s, same_capture))
        .child(scroll)
        .child(rule())
        .child(footer(s));
    row().grow(1.).min_h(0.).w_full().center().child(panel)
}
