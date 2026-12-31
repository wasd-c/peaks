//! The UI receives only allowlisted status keys. A locale change is applied
//! at display time and never changes the operation or polling state.
pub(crate) const SAVED: &str = "saved";
pub(crate) const ADDED: &str = "added";
pub(crate) const RENEWED: &str = "renewed";
pub(crate) const LAUNCHED: &str = "launched";
pub(crate) const CONNECTED: &str = "connected";

const MESSAGES: &[(&str, [&str; 3])] = &[
    (
        "remove_game",
        [
            "Close the game before removing the active account from Peaks.",
            "Ferme le jeu avant de retirer le compte actif de Peaks.",
            "Peaks에서 활성 계정을 삭제하려면 먼저 게임을 종료하세요.",
        ],
    ),
    (
        "qr_image",
        [
            "Choose or paste a PNG, JPEG, BMP or WebP image up to 8 MB.",
            "Choisis ou copie une image PNG, JPEG, BMP ou WebP de 8 Mo maximum.",
            "8MB 이하의 PNG, JPEG, BMP 또는 WebP 이미지를 선택하거나 붙여넣으세요.",
        ],
    ),
    (
        "qr_invalid",
        [
            "This Riot QR code is unreadable or has expired. Try a new code.",
            "QR Riot illisible ou expiré. Réessaie avec un nouveau code.",
            "Riot QR 코드를 읽을 수 없거나 만료되었습니다. 새 코드로 다시 시도하세요.",
        ],
    ),
    (
        "copied",
        [
            "Code copied for 15 seconds",
            "Code copié pour 15 secondes",
            "코드가 15초 동안 복사됩니다",
        ],
    ),
    (
        "mfa",
        [
            "Enabling multi-factor authentication…",
            "Activation de la double authentification…",
            "다단계 인증 활성화 중…",
        ],
    ),
    (
        "mfa_browser",
        [
            "Finish Riot verification in your browser.",
            "Termine la vérification MFA dans le navigateur Riot.",
            "브라우저에서 Riot 인증을 완료하세요.",
        ],
    ),
    (
        "mfa_enabled",
        [
            "Multi-factor authentication enabled and verified",
            "Double authentification activée et vérifiée",
            "다단계 인증을 활성화하고 확인했습니다",
        ],
    ),
    (
        "mfa_saved",
        [
            "MFA code saved. Check that Riot has enabled it.",
            "Code MFA enregistré. Vérifie son activation chez Riot.",
            "다단계 인증 코드가 저장되었습니다. Riot에서 활성화 여부를 확인하세요.",
        ],
    ),
    (
        "mfa_email",
        [
            "Verify your email address with Riot and try again.",
            "Vérifie ton adresse e-mail chez Riot, puis réessaie.",
            "Riot에서 이메일을 인증한 후 다시 시도하세요.",
        ],
    ),
    (
        "mfa_exists",
        [
            "An authenticator is already registered",
            "Un authentificateur est déjà enregistré",
            "이미 인증 앱이 등록되어 있습니다",
        ],
    ),
    (
        "browser_missing",
        [
            "Install Chrome or Edge to sign in.",
            "Installe Chrome ou Edge pour te connecter.",
            "로그인하려면 Chrome 또는 Edge를 설치하세요.",
        ],
    ),
    (
        "detecting",
        [
            "Detecting Riot Client…",
            "Détection Riot…",
            "라이엇 클라이언트 감지 중…",
        ],
    ),
    (
        "launch_failed",
        [
            "Signed in, but the game could not start",
            "Compte connecté, lancement du jeu impossible",
            "로그인했지만 게임을 실행할 수 없습니다",
        ],
    ),
    ("busy", ["Working…", "Opération en cours…", "처리 중…"]),
    (
        "browser",
        [
            "Finish signing in to Riot in your browser.",
            "Termine la connexion Riot dans le navigateur.",
            "브라우저에서 Riot 로그인을 완료하세요.",
        ],
    ),
    (
        "switch",
        [
            "Signing in to Riot Client…",
            "Connexion au client Riot…",
            "라이엇 클라이언트 로그인 중…",
        ],
    ),
    (
        ADDED,
        ["Account added", "Compte ajouté", "계정이 추가되었습니다"],
    ),
    (
        "local_only",
        [
            "Local account recognized. Sign-in details were not saved.",
            "Compte local reconnu, reconnexion non enregistrée",
            "로컬 계정을 인식했습니다. 로그인 정보는 저장되지 않았습니다.",
        ],
    ),
    (
        "client_required",
        [
            "Sign in to Riot Client and try again.",
            "Connecte-toi au client Riot puis réessaie.",
            "라이엇 클라이언트에 로그인한 후 다시 시도하세요.",
        ],
    ),
    (
        "checking_client",
        [
            "Checking the active Riot account…",
            "Vérification du compte Riot actif…",
            "활성 Riot 계정 확인 중…",
        ],
    ),
    (SAVED, ["Saved", "Enregistré", "저장됨"]),
    (
        "settings",
        [
            "Preferences saved",
            "Préférences enregistrées",
            "설정을 저장했습니다",
        ],
    ),
    (
        CONNECTED,
        ["Signed in", "Compte connecté", "로그인했습니다"],
    ),
    (
        RENEWED,
        [
            "Riot session saved",
            "Session Riot enregistrée",
            "Riot 세션을 저장했습니다",
        ],
    ),
    (
        LAUNCHED,
        [
            "Game launch requested",
            "Lancement demandé",
            "게임 실행을 요청했습니다",
        ],
    ),
    (
        "logout",
        ["Signed out", "Compte déconnecté", "로그아웃했습니다"],
    ),
    (
        "followed",
        [
            "Player followed",
            "Joueur suivi",
            "플레이어를 팔로우했습니다",
        ],
    ),
    (
        "unfollowed",
        [
            "Player unfollowed",
            "Joueur retiré du suivi",
            "플레이어 팔로우를 취소했습니다",
        ],
    ),
    (
        "removed",
        [
            "Account removed from Peaks",
            "Compte retiré de Peaks",
            "Peaks에서 계정을 삭제했습니다",
        ],
    ),
    (
        "opened",
        [
            "Account management opened",
            "Gestion du compte ouverte",
            "계정 관리 페이지를 열었습니다",
        ],
    ),
    (
        "updated",
        [
            "Stats refreshed",
            "Statistiques actualisées",
            "통계를 새로고침했습니다",
        ],
    ),
    (
        "cancelled",
        ["Cancelled", "Opération annulée", "취소했습니다"],
    ),
    (
        "game",
        [
            "Close the game before switching accounts or signing out.",
            "Ferme le jeu avant de changer de compte ou de te déconnecter.",
            "계정을 전환하거나 로그아웃하려면 먼저 게임을 종료하세요.",
        ],
    ),
    (
        "reauth",
        [
            "Open your profile and select Reconnect.",
            "Ouvre ton profil puis choisis « Reconnexion ».",
            "프로필에서 다시 연결을 선택하세요.",
        ],
    ),
    (
        "mismatch",
        [
            "The active Riot account does not match the selected profile.",
            "Le compte Riot connecté ne correspond pas au profil choisi.",
            "활성 Riot 계정이 선택한 프로필과 일치하지 않습니다.",
        ],
    ),
    (
        "failed",
        [
            "Could not finish. Check Riot Client or use your browser.",
            "Échec de l’opération. Vérifie le client Riot ou utilise le navigateur.",
            "작업을 완료하지 못했습니다. 라이엇 클라이언트를 확인하거나 브라우저를 사용하세요.",
        ],
    ),
    (
        "invalid",
        [
            "Check the profile name, game and icon.",
            "Vérifie le nom, le jeu et l’icône du profil.",
            "프로필 이름, 게임 및 아이콘을 확인하세요.",
        ],
    ),
];

pub(super) fn status_key(raw: Option<&str>) -> &'static str {
    MESSAGES
        .iter()
        .find(|(key, _)| Some(*key) == raw)
        .map_or("", |(key, _)| key)
}

pub(crate) fn message(status: &str) -> [&'static str; 3] {
    MESSAGES
        .iter()
        .find(|(key, _)| *key == status)
        .map_or([""; 3], |(_, labels)| *labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_keys_are_unique_and_localized_and_unknown_values_are_never_shown() {
        let mut keys = std::collections::BTreeSet::new();
        for (key, labels) in MESSAGES {
            assert!(keys.insert(key));
            assert_eq!(status_key(Some(key)), *key);
            assert_eq!(message(key), *labels);
            assert!(labels.iter().all(|text| !text.trim().is_empty()));
        }
        assert_eq!(status_key(Some("unknown-raw-provider-error")), "");
        assert_eq!(message("unknown-raw-provider-error"), [""; 3]);
    }
}
