//! Opt-in supervisor pipe harness; no program launch or profile selection.
#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        use std::{
            ffi::OsStr,
            io::{self, BufReader, IsTerminal},
        };
        let mut args = std::env::args_os().skip(1);
        let input = io::stdin();
        let output = io::stdout();
        if args.next().as_deref() == Some(OsStr::new("--stdio-demo-archive-headless"))
            && args.next().is_none()
            && !input.is_terminal()
            && !output.is_terminal()
            && peaks_rune::product_bridge::smoke_demo_archive_rune_pipe(
                BufReader::new(input),
                output,
            )
            .is_ok()
        {
            eprintln!("packaged demo archive: Rune headless views verified");
            return std::process::ExitCode::SUCCESS;
        }
    }
    eprintln!("packaged demo archive: isolated synthetic smoke failed");
    std::process::ExitCode::from(2)
}
