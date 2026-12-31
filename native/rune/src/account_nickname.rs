//! Shared nickname boundary for the UI and isolated fixture peer.
pub(crate) use crate::preview_account_edit::NicknameIssue as NicknameError;

/// Mirror normalize_account_nickname: reject Unicode general category C
/// before trimming, then count Unicode scalars, never cut the stored label.
/// Rune uses its pinned Unicode 17 table; Python's table version may differ
/// for newly assigned characters. Rust strings cannot contain surrogates.
pub(crate) fn normalize_nickname(value: &str) -> Result<&str, NicknameError> {
    let unicode = rune::text::engine::unicode::UnicodeData::new();
    let other_categories =
        ['\0', '\u{200d}', '\u{e000}', '\u{0378}'].map(|example| unicode.general_category(example));
    if value
        .chars()
        .any(|c| other_categories.contains(&unicode.general_category(c)))
    {
        return Err(NicknameError::UnsupportedCharacter);
    }
    let nickname = value.trim();
    if nickname.chars().take(65).count() > 64 {
        return Err(NicknameError::TooLong);
    }
    Ok(nickname)
}
