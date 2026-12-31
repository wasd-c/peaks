// Labels mirrored from the existing EN/FR/KO locale catalogs.
pub const NAV_LABELS: [[&str; 5]; 3] = [
    [
        "Accounts",
        "Player search",
        "Watchlist",
        "Current match",
        "Settings",
    ],
    [
        "Comptes",
        "Recherche de joueurs",
        "Joueurs suivis",
        "Partie en cours",
        "Paramètres",
    ],
    [
        "계정",
        "플레이어 검색",
        "관심 플레이어",
        "현재 게임",
        "설정",
    ],
];
pub const SEARCH_LABELS: [[&str; 5]; 3] = [
    [
        "Find a player",
        "Search",
        "Recent searches",
        "Search results",
        "No players found",
    ],
    [
        "Trouver un joueur",
        "Rechercher",
        "Recherches récentes",
        "Résultats de recherche",
        "Aucun joueur trouvé",
    ],
    [
        "플레이어 찾기",
        "검색",
        "최근 검색",
        "검색 결과",
        "플레이어를 찾지 못했어요",
    ],
];
pub use peaks_rune::native_watchlist::LABELS as WATCH_LABELS;
pub const SETTINGS_LABELS: [[&str; 7]; 3] = [
    [
        "Privacy & security",
        "Appearance",
        "Startup & window",
        "Games",
        "Riot data",
        "Discord",
        "Updates",
    ],
    [
        "Confidentialité et sécurité",
        "Apparence",
        "Démarrage et fenêtre",
        "Jeux",
        "Données Riot",
        "Discord",
        "Mises à jour",
    ],
    [
        "개인정보 및 보안",
        "화면 설정",
        "시작 및 창",
        "게임",
        "Riot 데이터",
        "Discord",
        "업데이트",
    ],
];
pub const PRIVACY_LABELS: [[&str; 5]; 3] = [
    [
        "Automatic lock",
        "Streamer Mode",
        "Clipboard safety",
        "Security code",
        "Share app diagnostics",
    ],
    [
        "Verrouillage automatique",
        "Mode streamer",
        "Protection du presse-papiers",
        "Code de sécurité",
        "Partager les diagnostics de l’app",
    ],
    [
        "자동 잠금",
        "방송 모드",
        "클립보드 보호",
        "보안 코드",
        "앱 진단 정보 공유",
    ],
];
pub const SHELL_LABELS: [[&str; 3]; 3] = [
    ["Show sidebar", "Hide sidebar", "No active session"],
    [
        "Afficher la barre latérale",
        "Masquer la barre latérale",
        "Aucune session en cours",
    ],
    [
        "사이드바 표시",
        "사이드바 숨기기",
        "진행 중인 세션이 없어요",
    ],
];

pub(crate) const PREVIEW_TITLE: [&str; 3] = [
    "Offline preview (synthetic data)",
    "Aperçu local (données fictives)",
    "오프라인 미리보기 (예시 데이터)",
];
