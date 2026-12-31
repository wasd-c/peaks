//! Only the bundled workspace supervisor supplies these anonymous pipes.
#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]
#[cfg(any(
    feature = "preview-ui",
    feature = "qa-dev-reader",
    feature = "product-entry",
    feature = "qa-native"
))]
compile_error!("Build the standalone workspace without preview, QA or legacy installer features.");

use std::{
    io::{self, BufReader, IsTerminal},
    process::ExitCode,
};
fn main() -> ExitCode {
    if let [arg] = std::env::args_os().skip(1).collect::<Vec<_>>().as_slice()
        && let Some(token) = arg.to_str().and_then(|a| a.strip_prefix("--peaks-recent="))
        && token.len() == 32
        && token.bytes().all(|b| b.is_ascii_hexdigit())
    {
        if let Some(base) = std::env::var_os("LOCALAPPDATA") {
            use std::io::Write;
            let dir = std::path::PathBuf::from(base).join("Peaks").join("Rune");
            let temp = dir.join(format!("connect-{}.tmp", std::process::id()));
            if let Ok(mut out) = std::fs::File::create_new(&temp) {
                let ok = out.write_all(token.as_bytes()).is_ok();
                drop(out);
                if ok && std::fs::rename(&temp, dir.join("connect-window")).is_ok() {
                    return ExitCode::SUCCESS;
                }
                let _ = std::fs::remove_file(temp);
            }
        }
        return ExitCode::FAILURE;
    }
    if let [flag] = std::env::args_os().skip(1).collect::<Vec<_>>().as_slice()
        && matches!(flag.to_str(), Some("--peaks-open" | "--peaks-quit"))
    {
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
            && dir.ends_with("_internal")
            && let Some(root) = dir.parent()
            && std::process::Command::new(if root.join("Peaks.exe").is_file() {
                root.join("Peaks.exe")
            } else {
                root.join("Peaks Rune.exe")
            })
            .arg(flag)
            .spawn()
            .is_ok()
        {
            return ExitCode::SUCCESS;
        }
        return ExitCode::FAILURE;
    }
    let (input, output) = (io::stdin(), io::stdout());
    if input.is_terminal() || output.is_terminal() {
        return ExitCode::FAILURE;
    }
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    if args.next().is_some() {
        return ExitCode::FAILURE;
    }
    let reader = BufReader::new(input);
    let result = match flag.as_deref().and_then(|x| x.to_str()) {
        Some("--stdio-daily") => peaks_rune::product_bridge::run_dev_reader_pipe(reader, output),
        Some("--stdio-daily-headless") => {
            peaks_rune::product_bridge::smoke_dev_reader_pipe(reader, output)
        }
        _ => return ExitCode::FAILURE,
    };
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
