//! Native Settings surface for the actual Reader, not the synthetic preview.
//! Labels, rail, card geometry and row density are aligned to SettingsScreen.tsx.
//! Missing product integrations are explicitly unavailable, never fake controls.
use super::{
    BACK, Locale, ROOT, ReadSurface, SETTINGS_HEADING, button, games_settings_view, language_view,
    search_view, status,
};
use crate::{
    native_ui::{body, panel},
    product_reader::{Intent, Page},
    product_reduce_motion::ReduceMotionPreference,
    theme as t,
};
use rune::{Color, El, ScrollSpec, Tx, col, el, row, text, tok::TextStyle};
use crate::native_lucide::{self, Glyph as Lucide};

/// Exactly one valid section; never an out-of-range tab index or two active
/// sections. Selection changes cannot race a pending bridge preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Section {
    #[default]
    Privacy,
    Appearance,
    Startup,
    Games,
    Riot,
    Discord,
    Updates,
}

impl Section {
    const ALL: [Self; 7] = [
        Self::Privacy,
        Self::Appearance,
        Self::Startup,
        Self::Games,
        Self::Riot,
        Self::Discord,
        Self::Updates,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Privacy => "product-settings-privacy",
            Self::Appearance => "product-settings-appearance",
            Self::Startup => "product-settings-startup",
            Self::Games => "product-settings-games",
            Self::Riot => "product-settings-riot",
            Self::Discord => "product-settings-discord",
            Self::Updates => "product-settings-updates",
        }
    }

    fn label(self, l: Locale) -> &'static str {
        l.text(match self {
            Self::Privacy => [
                "Privacy & security",
                "Confidentialit\u{E9} et s\u{E9}curit\u{E9}",
                "\u{AC1C}\u{C778}\u{C815}\u{BCF4} \u{BC0F} \u{BCF4}\u{C548}",
            ],
            Self::Appearance => ["Appearance", "Apparence", "\u{BAA8}\u{C591}"],
            Self::Startup => [
                "Startup & window",
                "D\u{E9}marrage et fen\u{EA}tre",
                "\u{C2DC}\u{C791} \u{BC0F} \u{CC3D}",
            ],
            Self::Games => ["Games", "Jeux", "\u{AC8C}\u{C784}"],
            Self::Riot => [
                "Riot data",
                "Donn\u{E9}es Riot",
                "Riot \u{B370}\u{C774}\u{D130}",
            ],
            Self::Discord => ["Discord", "Discord", "Discord"],
            Self::Updates => [
                "Updates",
                "Mises \u{E0} jour",
                "\u{C5C5}\u{B370}\u{C774}\u{D2B8}",
            ],
        })
    }

    fn glyph(self) -> Glyph {
        match self {
            Self::Privacy => Glyph::Shield,
            Self::Appearance => Glyph::Monitor,
            Self::Startup => Glyph::Power,
            Self::Games => Glyph::Game,
            Self::Riot => Glyph::Data,
            Self::Discord => Glyph::Chat,
            Self::Updates => Glyph::Refresh,
        }
    }
}

/// Small vector UI icons; no external resource, font-dependent symbol or image
/// allocation. They match the original's thin outlined visual language.
#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Shield,
    Monitor,
    MonitorDown,
    Rocket,
    Power,
    Game,
    Data,
    Chat,
    Refresh,
    Lock,
    Eye,
    Clipboard,
    Key,
    Chart,
    Language,
    Spark,
    Search,
    Players,
    PanelLeft,
    Notes,
}

impl Glyph {
    fn lucide(self) -> Lucide {
        match self {
            Self::Shield => Lucide::ShieldCheck,
            Self::Monitor => Lucide::Monitor,
            Self::MonitorDown => Lucide::MonitorDown,
            Self::Rocket => Lucide::Rocket,
            Self::Power => Lucide::Power,
            Self::Game => Lucide::Gamepad2,
            Self::Data => Lucide::Database,
            Self::Chat => Lucide::MessageCircle,
            Self::Refresh => Lucide::RefreshCw,
            Self::Lock => Lucide::LockKeyhole,
            Self::Eye => Lucide::EyeOff,
            Self::Clipboard => Lucide::ClipboardCheck,
            Self::Key => Lucide::KeyRound,
            Self::Chart => Lucide::ChartColumn,
            Self::Language => Lucide::Languages,
            Self::Spark => Lucide::Sparkles,
            Self::Search => Lucide::Search,
            Self::Players => Lucide::UsersRound,
            Self::PanelLeft => Lucide::PanelLeft,
            Self::Notes => Lucide::FileText,
        }
    }
}

pub(super) fn icon(glyph: Glyph, color: Color) -> El {
    native_lucide::icon(glyph.lucide(), 16., color)
}

pub(super) fn rule() -> El {
    el().w_full().h(1.).fill(t::edge())
}

fn label(s: impl Into<String>) -> El {
    text(s.into())
        .font(TextStyle::new(14., 600.))
        .color(t::primary())
        .wrap()
}

fn detail(s: impl Into<String>) -> El {
    text(s.into())
        .font(TextStyle::new(11., 400.))
        .color(t::secondary())
        .wrap()
}

fn title(l: Locale) -> &'static str {
    l.text(["Settings", "Param\u{E8}tres", "\u{C124}\u{C815}"])
}

fn unavailable(l: Locale) -> &'static str {
    l.text([
        "Not connected",
        "Non raccord\u{E9}",
        "\u{BBF8}\u{C5F0}\u{ACB0}",
    ])
}

fn unknown(l: Locale) -> &'static str {
    l.text([
        "Not reported",
        "Non renseign\u{E9}",
        "\u{C815}\u{BCF4} \u{C5C6}\u{C74C}",
    ])
}

fn read_only(l: Locale) -> &'static str {
    l.text([
        "Read-only",
        "Lecture seule",
        "\u{C77D}\u{AE30} \u{C804}\u{C6A9}",
    ])
}

pub(super) fn select(s: &mut ReadSurface, tx: &mut Tx, section: Section) {
    if s.reader.page() == Page::Settings && !s.reader.loading() && s.settings_section != section {
        #[cfg(feature="dev-vault")]
        {s.dev.api_key=None;}
        s.settings_section = section;
        tx.instant();
        tx.focus_when_shown_in(ROOT, section.key(), tx.focus_visible());
    }
}

fn rail(s: &ReadSurface, horizontal: bool) -> El {
    let active = s.settings_section;
    let l = s.locale;
    let pending = s.reader.loading();
    let mut rail = if horizontal {
        col().w_full()
    } else {
        col().w(224.)
    };
    rail = rail
        .key("product-settings-tabs")
        .label(l.text([
            "Preference sections",
            "Rubriques des param\u{E8}tres",
            "\u{C124}\u{C815} \u{D56D}\u{BAA9}",
        ]))
        .role("tablist")
        .focus_group()
        .gap(if horizontal { 4. } else { 20. });
    let mut compact_row = row().w_full().gap(6.);
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let name = section.label(l);
        let selected = active == section;
        let base = row()
            .key(section.key())
            .role("tab")
            .label(name)
            .checked(selected)
            .focus_selected(selected)
            .focusable(true)
            .press_on_return()
            .aria_disabled(pending)
            .h(40.)
            .px(12.)
            .gap(8.)
            .radius(12.)
            .fill(if selected { t::muted() } else { t::surface() })
            .hover_fill(t::muted())
            .center_y()
            .child(icon(section.glyph(), t::primary()))
            .on_press(move |s: &mut ReadSurface, tx: &mut Tx| select(s, tx, section));
        let base = base.child(
            text(name)
                .font(TextStyle::new(13., 600.))
                .color(t::primary())
                .wrap(),
        );
        if horizontal {
            compact_row = compact_row.child(base.grow(1.).min_w(0.).px(8.).gap(6.));
            if index % 2 == 1 || index + 1 == Section::ALL.len() {
                rail = rail.child(compact_row);
                compact_row = row().w_full().gap(6.);
            }
        } else {
            rail = rail.child(base.w_full());
        }
    }
    rail
}

pub(super) fn tile(
    glyph: Glyph,
    name: &'static str,
    description: Option<String>,
    tail: El,
    narrow: bool,
) -> El {
    let mut copy = col().min_w(0.).grow(1.).gap(4.).child(label(name));
    if let Some(desc) = description {
        copy = copy.child(detail(desc));
    }
    let start = row()
        .size(32., 32.)
        .radius(12.)
        .fill(t::muted())
        .center()
        .child(icon(glyph, t::secondary()));
    let head = row().gap(12.).center_y().child(start).child(copy);
    if narrow {
        col()
            .w_full()
            .px(12.)
            .py(12.)
            .gap(10.)
            .child(head.w_full())
            .child(row().justify_end().child(tail))
    } else {
        row()
            .w_full()
            .min_h(64.)
            .px(16.)
            .py(10.)
            .gap(12.)
            .center_y()
            .child(head.grow(1.).min_w(0.))
            .child(tail)
    }
}

pub(super) fn value(l: Locale, key: &'static str, text: Option<String>, connected: bool) -> El {
    let visible = text.unwrap_or_else(|| {
        (if connected {
            unknown(l)
        } else {
            unavailable(l)
        })
        .into()
    });
    let node = col().gap(2.).child(
        row()
            .h(28.)
            .px(9.)
            .center_y()
            .radius(8.)
            .border(1., t::edge())
            .child(body(visible).key(key)),
    );
    if connected {
        node.child(detail(read_only(l)))
    } else {
        node
    }
}

#[cfg(feature="dev-vault")]
fn preference(key:&'static str,name:&'static str,field:&'static str,on:bool)->El{
    row().key(key).role("switch").label(name).checked(on).focusable(true).press_on_return()
        .size(38.,22.).px(3.).radius(11.).center_y()
        .fill(if on{Color::srgb(0x336f4d)}else{t::muted()})
        .child(if on{el().grow(1.)}else{el().w(0.)})
        .child(el().size(16.,16.).radius(8.).fill(t::primary()))
        .on_press(move|s:&mut ReadSurface|s.send_dev(crate::product_bridge::dev::Action::Preference(field,!on)))
}

fn privacy(s: &ReadSurface, narrow: bool) -> El {
    let l = s.locale;
    let snapshot = s.reader.settings_preferences().unwrap_or_default();
    let minutes = snapshot.auto_lock_minutes.map(|v| {
        if v == 0 {
            l.text([
                "On app close",
                "\u{C0} la fermeture",
                "\u{C571} \u{C885}\u{B8CC} \u{C2DC}",
            ])
            .into()
        } else {
            match l {
                Locale::Ko => format!("{v}\u{BD84}"),
                _ => format!("{v} {}", if v == 1 { "minute" } else { "minutes" }),
            }
        }
    });
    // The Settings page exists only under a public unlocked scope; never
    // infer that the reader has permission to enable/disable streamer mode.
    let streamer = s.reader.settings_preferences().map(|_| {
        l.text(["Off", "D\u{E9}sactiv\u{E9}", "\u{AEBC}\u{C9D0}"])
            .into()
    });
    let clipboard = snapshot.clipboard_clear_seconds.map(|v| match l {
        Locale::Ko => format!("{v}\u{CD08}"),
        _ => format!("{v} s"),
    });
    let clip_description = snapshot.clipboard_clear_seconds.map(|seconds| match l {
        Locale::Fr => format!("D\u{E9}lai configur\u{E9} : {seconds} secondes."),
        Locale::Ko => format!("\u{C124}\u{C815}\u{B41C} \u{C2DC}\u{AC04}: {seconds}\u{CD08}."),
        Locale::En => format!("Configured timeout: {seconds} seconds."),
    });
    let diagnostics=value(l,"product-settings-diagnostics",None,false);
    #[cfg(feature="dev-vault")]
    let diagnostics=if s.reader.is_dev_read_only(){
        preference("product-settings-diagnostics",l.text(["Share diagnostic data","Partager les diagnostics","진단 정보 공유"]),"shareDiagnostics",s.reader.desktop().is_some_and(|d|d.diagnostics))
    }else{diagnostics};
    let stream=value(l,"product-settings-streamer",streamer,true);
    let code=value(l,"product-settings-code",None,false);
    #[cfg(feature="dev-vault")]
    let (stream,code)=if s.reader.is_dev_read_only(){
        let change=l.text(["Change PIN","Modifier le code","PIN 변경"]);
        (preference("product-settings-streamer",l.text(["Streamer Mode","Mode streamer","스트리머 모드"]),"streamerMode",s.reader.aliases()),
        crate::native_ui::action("product-settings-code",change).child(body(change))
            .on_press(|s:&mut ReadSurface|s.send_dev(crate::product_bridge::dev::Action::ChangePin)))
    }else{(stream,code)};
    let timeout=value(l,"product-settings-auto-lock",minutes,true);
    #[cfg(feature="dev-vault")]
    let timeout=if s.reader.is_dev_read_only(){
        let mut options=row().key("product-settings-auto-lock").gap(4.);
        for m in [0u8,1,5,15,30,60]{
            let label=if m==0 {l.text(["On close","Fermeture","종료 시"]).to_owned()}else{format!("{m} min")};
            let selected=snapshot.auto_lock_minutes==Some(m.into());
            options=options.child(crate::native_ui::selected_action_chrome(selected).key(format!("idle-{m}")).role("radio").checked(selected).label(label.clone()).h(32.).px(8.).radius(8.)
                .center().child(body(label).color(t::selected_foreground(selected)))
                .on_press(move|s:&mut ReadSurface|s.send_dev(crate::product_bridge::dev::Action::Timeout(m))));
        }
        options
    }else{timeout};
    col().w_full()
        .child(tile(Glyph::Lock, l.text(["Automatic lock", "Verrouillage automatique", "\u{C790}\u{B3D9} \u{C7A0}\u{AE08}"]), None,
            timeout,narrow || cfg!(feature="dev-vault")))
        .child(rule())
        .child(tile(Glyph::Eye, l.text(["Streamer Mode","Mode streamer","\u{C2A4}\u{D2B8}\u{B9AC}\u{BA38} \u{BAA8}\u{B4DC}"]),
            Some(l.text(["Replace player names with aliases such as Player 1.","Remplace les noms par des alias comme Joueur 1.","\u{D50C}\u{B808}\u{C774}\u{C5B4} \u{C774}\u{B984}\u{C744} \u{BCC4}\u{CE6D}\u{C73C}\u{B85C} \u{D45C}\u{C2DC}\u{D569}\u{B2C8}\u{B2E4}."]).into()),
            stream,narrow))
        .child(rule())
        .child(tile(Glyph::Clipboard, l.text(["Clipboard safety","Protection du presse-papiers","\u{D074}\u{B9BD}\u{BCF4}\u{B4DC} \u{BCF4}\u{C548}"]),clip_description,
            value(l,"product-settings-clipboard",clipboard,true),narrow))
        .child(rule())
        .child(tile(Glyph::Key, l.text(["Security code","Code de s\u{E9}curit\u{E9}","\u{BCF4}\u{C548} \u{CF54}\u{B4DC}"]), None,
            code,narrow))
        .child(rule())
        .child(tile(Glyph::Chart, l.text(["Share app diagnostics","Partager les diagnostics de l'app","\u{C571} \u{C9C4}\u{B2E8} \u{C815}\u{BCF4} \u{ACF5}\u{C720}"]),
            Some(l.text(["Operation names, duration and outcome only. No player data.","Nom, durée et résultat des opérations. Aucune donnée de joueur.","작업 이름, 시간 및 결과만 포함합니다."]).into()),diagnostics,narrow))
}

fn appearance(s: &ReadSurface, narrow: bool) -> El {
    let l = s.locale;
    let name = l.text([
        "Reduce motion",
        "R\u{E9}duire les animations",
        "\u{B3D9}\u{C791} \u{C904}\u{C774}\u{AE30}",
    ]);
    let pending = s.reader.loading();
    let mode = s.reader.reduce_motion();
    #[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
    let writable = cfg!(feature="dev-vault") || !s.reader.is_dev_read_only();
    #[cfg(not(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault"))))]
    let writable = true;
    let motion = match mode {
        ReduceMotionPreference::Value(on) if writable => {
            // Read only the current value at activation, not a stale value
            // captured by a previous render after the asynchronous ACK.
            let control = row()
                .key("product-reduce-motion")
                .role("switch")
                .label(name)
                .checked(on)
                .aria_disabled(pending)
                .focusable(true)
                .press_on_return()
                .size(36., 20.)
                .px(3.)
                .radius(10.)
                .center_y()
                .fill(Color::srgb(if on { 0x336f4d } else { 0x535457 }))
                .child(if on { el().grow(1.) } else { el().w(0.) })
                .child(el().size(14., 14.).radius(7.).fill(t::primary()))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
                    if s.settings_section == Section::Appearance
                        && let ReduceMotionPreference::Value(current) = s.reader.reduce_motion()
                    {
                        #[cfg(feature="dev-vault")]
                        if s.reader.is_dev_read_only(){
                            s.send_dev(crate::product_bridge::dev::Action::Motion(!current));
                            return;
                        }
                        s.perform(tx, Intent::SetReduceMotion(!current));
                    }
                });
            control
        }
        ReduceMotionPreference::Value(_) => status(
            "synthetic-dev-motion-readonly",
            l.text([
                "Motion preference: read-only in DEV.",
                "Animations : lecture seule en DEV.",
                "DEV \u{C77D}\u{AE30} \u{C804}\u{C6A9}",
            ]),
        ),
        _ => status("product-motion-unsupported", unknown(l)),
    };
    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    let (layout_available,layout_saved)=s.layout_preference.as_ref().map_or((false,false),|p|(p.available(),p.saved()));
    #[cfg(not(all(windows, any(feature = "product-installed-host", feature="daily", test))))]
    let (layout_available,layout_saved)=(false,false);
    let layout_info=if layout_saved {
        l.text(["Saved on this device.","Enregistré sur cet appareil.","이 기기에 저장됨."])
    }else if layout_available {
        l.text(["Layout changes are saved on this device.","Les changements de disposition sont enregistrés sur cet appareil.","레이아웃 변경을 이 기기에 저장합니다."])
    }else{
        l.text(["Applies until Peaks is closed.","S'applique jusqu'à la fermeture de Peaks.","Peaks를 닫을 때까지 적용됩니다."])
    };
    let layout_label=l.text(["Account layout and sidebar","Disposition des comptes et barre latérale","계정 레이아웃 및 사이드바"]);
    let layout_value=l.text(match s.account_layout {
        super::AccountLayout::Carousel => ["Carousel","Carrousel","캐러셀"],
        super::AccountLayout::Cards => ["Cards","Cartes","카드"],
        super::AccountLayout::Portraits => ["Grid","Grille","그리드"],
    });
    let sidebar_value=l.text(if s.workspace_collapsed {["Collapsed","Réduite","접힘"]}else{["Expanded","Déployée","펼침"]});
    let layout_status=col().gap(4.)
        .child(body(format!("{layout_value} · {sidebar_value}")).key("product-layout-value"))
        .child(detail(layout_info).key("product-layout-persistence"));
    let mut content = col().w_full()
        .child(tile(Glyph::Language,l.text(["Language","Langue","\u{C5B8}\u{C5B4}"]),None,language_view::settings_controls(s),narrow))
        .child(rule())
        .child(tile(Glyph::Spark,name,Some(l.text(["Limit animations and ambient effects.","Limite les animations et les effets d'ambiance.","\u{C560}\u{B2C8}\u{BA54}\u{C774}\u{C158}\u{C744} \u{C904}\u{C785}\u{B2C8}\u{B2E4}."]).into()),motion,narrow)) .child(rule())
        .child(tile(Glyph::PanelLeft,layout_label,None,layout_status,narrow));
    if pending {
        content = content.child(col().px(16.).py(8.).child(status(
            "product-motion-pending",
            l.text([
                "Saving preference.",
                "Enregistrement du r\u{E9}glage.",
                "\u{C800}\u{C7A5} \u{C911}",
            ]),
        )));
    }
    content
}

fn pending_sections(s: &ReadSurface, narrow: bool) -> El {
    let l = s.locale;
    let mut pane = col().w_full();
    let rows = match s.settings_section {
        Section::Startup => vec![
            (
                Glyph::Power,
                "product-settings-start-login",
                l.text([
                    "Start with the computer",
                    "Lancer au d\u{E9}marrage de l'ordinateur",
                    "\u{C2DC}\u{C791}\u{D560} \u{B54C} \u{C2E4}\u{D589}",
                ]),
            ),
            (
                Glyph::Monitor,
                "product-settings-start-minimized",
                l.text([
                    "Start minimized",
                    "D\u{E9}marrer en mode r\u{E9}duit",
                    "\u{CD5C}\u{C18C}\u{D654}\u{D558}\u{C5EC} \u{C2DC}\u{C791}",
                ]),
            ),
            (
                Glyph::MonitorDown,
                "product-settings-close",
                l.text([
                    "Minimize on close",
                    "R\u{E9}duire \u{E0} la fermeture",
                    "\u{B2EB}\u{C744} \u{B54C} \u{CD5C}\u{C18C}\u{D654}",
                ]),
            ),
        ],
        Section::Discord => vec![(
            Glyph::Chat,
            "product-settings-discord-presence",
            l.text([
                "Discord presence",
                "Pr\u{E9}sence Discord",
                "Discord \u{D65C}\u{B3D9}",
            ]),
        )],
        Section::Updates => vec![(
            Glyph::Refresh,
            "product-settings-software-updates",
            l.text([
                "Software updates",
                "Mises \u{E0} jour de l'application",
                "\u{C571} \u{C5C5}\u{B370}\u{C774}\u{D2B8}",
            ]),
        )],
        _ => vec![],
    };
    for (i, (glyph, key, name)) in rows.into_iter().enumerate() {
        if i > 0 {
            pane = pane.child(rule());
        }
        #[cfg(feature="dev-vault")]
        if s.reader.is_dev_read_only() && let Some(d)=s.reader.desktop(){
            let setting=match key{
                "product-settings-start-login"=>Some(("startAtLogin",d.login)),
                "product-settings-start-minimized"=>Some(("startMinimized",d.minimized)),
                "product-settings-close"=>Some(("minimizeOnClose",d.tray.unwrap_or(true))),
                "product-settings-discord-presence"=>Some(("shareDiscord",d.sharing)),
                _=>None
            };
            if let Some((field,on))=setting{
                let description=if field=="shareDiscord"{
                    Some(if s.reader.aliases(){l.text(["Paused in streamer mode","En pause en mode streamer","스트리머 모드에서 일시 중지"])}else{
                    match d.discord{
                        "connected"=>l.text(["Connected to Discord","Connecté à Discord","Discord 연결됨"]),
                        "connecting"=>l.text(["Connecting","Connexion en cours","연결 중"]),
                        "offline"=>l.text(["Waiting for Discord desktop","En attente de Discord sur ce PC","Discord 대기 중"]),
                        "idle"=>l.text(["Waiting for a game","En attente d’une partie","게임 대기 중"]),
                        _=>l.text(["Share game and score while unlocked","Partager le jeu et le score quand Rune est déverrouillé","잠금 해제 중 게임 및 점수 공유"])
                    }}.to_owned())
                }else{None};
                pane=pane.child(tile(glyph,name,description,preference(key,name,field,on),narrow));
                continue;
            }
        }
        pane = pane.child(tile(glyph, name, None, value(l, key, None, false), narrow));
    }
    pane
}

fn riot_data(s: &ReadSurface, narrow: bool) -> El {
    let l = s.locale;
    let available = s.reader.settings_search_available();
    let api = s
        .reader
        .settings_preferences()
        .and_then(|v| v.riot_api_configured);
    let configured = api.map(|on| {
        if on {
            l.text(["Configured", "Configur\u{E9}", "\u{AD6C}\u{C131}\u{B428}"])
                .into()
        } else {
            l.text([
                "Not configured",
                "Non configur\u{E9}",
                "\u{BBF8}\u{AD6C}\u{C131}",
            ])
            .into()
        }
    });
    let pane=col()
        .w_full()
        .child(tile(
            Glyph::Search,
            search_view::title(l),
            None,
            value(
                l,
                "product-settings-search-status",
                available.then(|| {
                    l.text([
                        "Available",
                        "Disponible",
                        "\u{C0AC}\u{C6A9} \u{AC00}\u{B2A5}",
                    ])
                    .into()
                }),
                available,
            ),
            narrow,
        ))
        .child(rule())
        .child(tile(
            Glyph::Key,
            l.text([
                "Developer API key",
                "Cl\u{E9} API d\u{E9}veloppeur",
                "\u{AC1C}\u{BC1C}\u{C790} API \u{D0A4}",
            ]),
            None,
            value(l, "product-settings-api-configured", configured, true),
            narrow,
        ));
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only(){
        let label=l.text(["Riot API key","Clé API Riot","Riot API 키"]);
        let save=l.text(["Save","Enregistrer","저장"]);
        let empty=rune::TextEdit::default().secure();
        let field=s.dev.api_key.as_ref().unwrap_or(&empty);
        return pane.child(row().w_full().gap(12.).center_y()
            .child(crate::native_account_grid::find_account(field,"daily-api-key",label,"RGAPI-")
                .secure().max_len(256).grow(1.).min_w(0.)
                .on_edit(|s:&mut ReadSurface|s.dev.api_key.get_or_insert_with(||rune::TextEdit::default().secure())))
            .child(crate::native_ui::action("daily-api-save",save).child(text(save).color(t::primary()))
                .on_press(|s:&mut ReadSurface|{
                    if let Some(key)=s.dev.api_key.take() && !key.text.trim().is_empty(){
                        s.send_dev(crate::product_bridge::dev::Action::ApiKey(key.text.trim().to_owned()));
                    }
                })));
    }
    pane
}

#[cfg(feature = "daily")]
fn rune_updates(s: &ReadSurface, narrow: bool) -> El {
    use crate::product_bridge::dev::{Action, Update};
    use crate::native_ui::action;
    let l = s.locale;
    let update = s.reader.desktop().map(|d| &d.update).unwrap_or(&Update::Idle);
    let status = match update {
        Update::Checking => l.text(["Checking for updates…", "Recherche en cours…", "업데이트 확인 중…"]),
        Update::Available(_) => l.text(["A new version is available", "Nouvelle version disponible", "새 버전이 있습니다"]),
        Update::Current => l.text(["Peaks Rune is up to date", "Peaks Rune est à jour", "Peaks Rune이 최신 버전입니다"]),
        Update::Unpublished => l.text(["No stable Rune release found", "Aucune version stable de Rune trouvée", "안정 버전을 찾지 못했습니다"]),
        Update::Offline => l.text(["Couldn’t check for updates", "Vérification impossible", "업데이트를 확인할 수 없습니다"]),
        Update::Idle => l.text(["Software updates","Mises à jour de l’application","앱 업데이트"]),
    };
    let version = crate::native_release_notes::daily_version();
    let check = l.text(["Check for updates","Rechercher des mises à jour","업데이트 확인"]);
    let enabled = update != &Update::Checking && !s.reader.dev_busy() && !s.reader.loading();
    let mut button = action("rune-check-updates", check).h(34.).radius(10.)
        .focusable(enabled).aria_disabled(!enabled)
        .child(text(check).color(if enabled { t::primary() } else { t::secondary() }));
    if enabled {
        button = button.on_press(|s: &mut ReadSurface| {
            s.send_dev(Action::Preference("checkRuneUpdates", true));
        });
    }
    let mut content = col().w_full().key("product-settings-software-updates")
        .child(tile(Glyph::Refresh,status,Some(format!("Peaks Rune {version}")),button,narrow));
    if let Update::Available(available) = update {
        let title = l.text(["Latest stable release","Dernière version stable","최신 안정 버전"]);
        let open = l.text(["View release","Voir la version","릴리스 보기"]);
        let link = action("rune-release-link",open)
            .href(format!("https://github.com/wasd-c/peaks/releases/tag/v{available}"))
            .child(text(open).color(t::primary()));
        content = content.child(rule()).child(tile(Glyph::Notes,title,
            Some(format!("Peaks Rune {available}")),link,narrow));
    }
    content
}

fn section_content(s: &ReadSurface, narrow: bool) -> El {
    let inner = match s.settings_section {
        Section::Privacy => privacy(s, narrow),
        Section::Appearance => appearance(s, narrow),
        #[cfg(feature = "dev-vault")]
        Section::Games if s.reader.is_dev_read_only() => super::dev_panel::games(s),
        Section::Games => games_settings_view::view(
            s.locale,
            s.reader.game_preferences().unwrap_or_default(),
            narrow,
        ),
        Section::Riot => riot_data(s, narrow),
        #[cfg(feature = "daily")]
        Section::Updates if s.reader.is_dev_read_only() => rune_updates(s, narrow || s.locale == Locale::Fr),
        _ => pending_sections(s, narrow),
    };
    panel()
        .key("product-settings-details")
        .role("tabpanel")
        .label(s.settings_section.label(s.locale))
        .fill(t::card())
        .radius(16.)
        .child(inner)
}

const NOTES_ENTRY: &str = "product-release-notes";

fn open_notes(s: &mut ReadSurface, tx: &mut Tx) {
    if s.reader.page() == Page::Settings && !s.reader.loading() && !s.release_notes_open {
        s.release_notes_open = true;
        tx.instant();
        tx.focus_when_shown_in(
            ROOT,
            crate::native_release_notes::PRODUCT_KEYS.dismiss,
            tx.focus_visible(),
        );
    }
}

pub(super) fn close_notes(s: &mut ReadSurface, tx: &mut Tx) {
    if s.release_notes_open {
        s.release_notes_open = false;
        tx.instant();
        tx.focus_when_shown_in(ROOT, NOTES_ENTRY, tx.focus_visible());
    }
}

fn notes_footer(s: &ReadSurface) -> El {
    let l = s.locale;
    let label = l.text(crate::native_release_notes::RELEASE_NOTES);
    let version = format!("Electron {}", crate::native_release_notes::VERSION);
    #[cfg(feature="daily")]
    let version = if s.reader.is_dev_read_only() {
        format!("Peaks Rune {}", crate::native_release_notes::daily_version())
    } else { version };
    let mut button = row()
        .key(NOTES_ENTRY)
        .role("button")
        .label(label)
        .h(32.)
        .px(12.)
        .gap(8.)
        .center()
        .radius(8.)
        .border(1., t::edge())
        .focus_border(t::accent())
        .focusable(!s.reader.loading())
        .press_on_return()
        .aria_disabled(s.reader.loading())
        .hover_fill(t::muted())
        .child(icon(Glyph::Notes, t::primary()))
        .child(
            text(label)
                .font(TextStyle::new(12., 550.))
                .color(t::primary())
                .a11y_hidden(),
        );
    if !s.reader.loading() {
        button = button.on_press(open_notes);
    }
    row()
        .center_y()
        .gap(8.)
        .child(detail(version))
        .child(button)
}

pub(super) fn view(s: &ReadSurface, width: f32) -> El {
    let l = s.locale;
    let pending = s.reader.loading();
    let wide = width >= 760.;
    let rail_horizontal = width < 760.;
    let narrow = width < 860. && (!cfg!(feature="daily") || width<680.);
    let title = title(l);
    let tabs = rail(s, rail_horizontal);
    let main_section = if rail_horizontal {
        col()
            .grow(1.)
            .min_h(0.)
            .w_full()
            .gap(12.)
            .child(tabs)
            .child(
                col()
                    .grow(1.)
                    .min_h(0.)
                    .w_full()
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(section_content(s, narrow)),
            )
    } else {
        row()
            .grow(1.)
            .min_h(0.)
            .w_full()
            .gap(23.)
            .child(
                row()
                    .w(225.)
                    .min_h(0.)
                    .child(
                        col()
                            .w(224.)
                            .min_h(0.)
                            .scroll(ScrollSpec {
                                stick_bottom: false,
                            })
                            .child(tabs),
                    )
                    .child(el().w(1.).fill(t::edge())),
            )
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .min_h(0.)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(section_content(s, narrow)),
            )
    };
    panel()
        .key("product-settings-content")
        .role("region")
        .label(title)
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .fill(t::surface())
        .radius(18.)
        .child(
            row().h(64.).px(24.).center_y().child(
                text(title)
                    .font(TextStyle::new(24., 600.))
                    .color(t::primary())
                    .key(SETTINGS_HEADING)
                    .role("heading")
                    .level(1)
                    .focusable(true)
                    .tab_index(-1),
            ),
        )
        .child(rule())
        .child(
            col()
                .grow(1.)
                .min_h(0.)
                .px(if wide { 24. } else { 12. })
                .py(24.)
                .gap(20.)
                .child(main_section)
                .child(rule())
                .child(
                    row()
                        .h(28.)
                        .center_y()
                        .child(
                            button(
                                BACK,
                                l.text(["Back", "Retour", "\u{B4A4}\u{B85C}"]),
                                Intent::Back,
                            )
                            .aria_disabled(pending),
                        )
                        .child(el().grow(1.))
                        .child(notes_footer(s)),
                ),
        )
}
