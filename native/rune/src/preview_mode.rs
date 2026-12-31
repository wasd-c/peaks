//! Explicit synthetic launch modes. Configuration and OS integrations must not
//! silently bleed from the standard preview into an isolated fixture process.
use std::ffi::OsString;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PreviewMode {
    #[default]
    Standard,
    FirstRun,
    EmptyAccounts,
    RecapSummary,
    ReleaseNotesReference,
    PosterOutput(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ConflictingFlags;

impl PreviewMode {
    const ISOLATED: [(&'static str, Self); 4] = [
        ("--peaks-preview-first-run", Self::FirstRun),
        ("--peaks-preview-empty-accounts", Self::EmptyAccounts),
        ("--peaks-preview-recap-summary", Self::RecapSummary),
        (
            "--peaks-preview-release-notes-reference",
            Self::ReleaseNotesReference,
        ),
    ];

    pub(crate) fn parse(args: &[OsString]) -> Result<Self, ConflictingFlags> {
        let mut peaks = args
            .iter()
            .filter_map(|arg| arg.to_str())
            .filter(|text| text.starts_with("--peaks-"));
        if let Some(flag) = peaks.find(|text| text.starts_with("--peaks-preview-poster-output")) {
            if args
                .iter()
                .filter_map(|arg| arg.to_str())
                .filter(|arg| arg.starts_with("--peaks-"))
                .count()
                != 1
            {
                return Err(ConflictingFlags);
            }
            return flag
                .strip_prefix("--peaks-preview-poster-output=")
                .filter(|profile| !profile.is_empty())
                .map(|profile| Self::PosterOutput(profile.into()))
                .ok_or(ConflictingFlags);
        }
        let Some((flag, mode)) = Self::ISOLATED
            .iter()
            .cloned()
            .find(|(flag, _)| args.iter().any(|arg| arg == *flag))
        else {
            return Ok(Self::Standard);
        };
        if args.iter().filter(|arg| *arg == flag).count() != 1
            || args.iter().any(|arg| {
                arg.to_str()
                    .is_some_and(|text| text.starts_with("--peaks-") && text != flag)
            })
        {
            return Err(ConflictingFlags);
        }
        Ok(mode)
    }
}

/// Only this narrow CLI dialect is accepted for real-PNG QA. In particular
/// --native, inspect listeners/URLs and app flags other than the one opt-in
/// must not be interpreted by the Rune runner.
pub(crate) fn poster_headless_args(args: &[OsString]) -> bool {
    let mut args = args.iter();
    let mut required = [false; 3];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(raw) = args.next() {
        let Some(flag) = raw.to_str() else {
            return false;
        };
        if flag.starts_with("--peaks-preview-poster-output=") {
            continue;
        }
        if !seen.insert(flag) {
            return false;
        }
        match flag {
            "--realtime" => continue,
            "--script" => required[0] = true,
            "--snap" => required[1] = true,
            "--tree" => required[2] = true,
            "--size" | "--scale" | "--prefer" | "--at" => {}
            _ => return false,
        }
        if !args
            .next()
            .and_then(|arg| arg.to_str())
            .is_some_and(|value| !value.is_empty() && !value.starts_with("--"))
        {
            return false;
        }
    }
    required.into_iter().all(|found| found)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(flags: &[&str]) -> Result<PreviewMode, ConflictingFlags> {
        PreviewMode::parse(&flags.iter().map(OsString::from).collect::<Vec<_>>())
    }
    #[test]
    fn standard_preview_keeps_existing_runner_arguments() {
        assert_eq!(parse(&[]), Ok(PreviewMode::Standard));
        assert_eq!(
            parse(&["--peaks-release-tray-gpu"]),
            Ok(PreviewMode::Standard)
        );
    }
    #[test]
    fn rune_headless_args_are_allowed_without_app_state() {
        assert_eq!(
            parse(&[
                "--peaks-preview-first-run",
                "--size",
                "1280x720",
                "--snap",
                "frame.png"
            ]),
            Ok(PreviewMode::FirstRun)
        );
        assert_eq!(
            parse(&["--peaks-preview-empty-accounts", "--realtime"]),
            Ok(PreviewMode::EmptyAccounts)
        );
        assert_eq!(
            parse(&["--peaks-preview-recap-summary", "--script", "recipe.json"]),
            Ok(PreviewMode::RecapSummary)
        );
    }
    #[test]
    fn poster_output_requires_one_explicit_lab_name_and_no_peaks_flags() {
        assert_eq!(
            parse(&[
                "--peaks-preview-poster-output=example",
                "--snap",
                "output.png"
            ]),
            Ok(PreviewMode::PosterOutput("example".into()))
        );
        for args in [
            vec!["--peaks-preview-poster-output"],
            vec!["--peaks-preview-poster-output="],
            vec![
                "--peaks-preview-poster-output=one",
                "--peaks-preview-poster-output=two",
            ],
            vec![
                "--peaks-preview-recap-summary",
                "--peaks-preview-poster-output=one",
            ],
        ] {
            assert_eq!(parse(&args), Err(ConflictingFlags));
        }
    }

    #[test]
    fn poster_output_accepts_only_the_cli_headless_dialect() {
        let parsed = |flags: &[&str]| {
            poster_headless_args(&flags.iter().map(OsString::from).collect::<Vec<_>>())
        };
        let valid = [
            "--peaks-preview-poster-output=example",
            "--snap",
            "output.png",
            "--tree",
            "tree.json",
            "--script",
            "actions.json",
        ];
        assert!(parsed(&valid));
        assert!(!parsed(&valid[..valid.len() - 1]));
        for rejected in ["--native", "--inspect-socket", "--snap", "--"] {
            let extended = valid.into_iter().chain([rejected]).collect::<Vec<_>>();
            assert!(!parsed(&extended));
        }
    }

    #[test]
    fn rejects_duplicate_mode_or_additional_app_switches() {
        assert_eq!(
            parse(&["--peaks-preview-first-run", "--peaks-preview-first-run"]),
            Err(ConflictingFlags)
        );
        assert_eq!(
            parse(&[
                "--peaks-preview-recap-summary",
                "--peaks-preview-empty-accounts"
            ]),
            Err(ConflictingFlags)
        );
        assert_eq!(
            parse(&[
                "--peaks-preview-empty-accounts",
                "--peaks-preview-preferences",
                "unrelated"
            ]),
            Err(ConflictingFlags)
        );
    }
}
