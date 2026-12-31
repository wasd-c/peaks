//! Only the supervisor wires this CLI to an independently attested demo peer.
#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        use std::{
            ffi::OsStr,
            io::{self, BufReader, IsTerminal},
        };
        let mut args = std::env::args_os().skip(1);
        let mode = args.next();
        let input = io::stdin();
        let output = io::stdout();
        if args.next().is_none() && !input.is_terminal() && !output.is_terminal() {
            let passed = match mode.as_deref() {
                Some(arg) if arg == OsStr::new("--stdio-locked-demo") => {
                    peaks_rune::product_bridge::smoke_locked_reader_pipe(
                        BufReader::new(input),
                        output,
                    )
                    .is_ok()
                    .then_some("packaged reader: locked state and zero running games verified")
                }
                #[cfg(feature = "qa-product-reader-headless")]
                Some(arg) if arg == OsStr::new("--stdio-locked-rune-headless") => {
                    peaks_rune::product_bridge::smoke_locked_headless_rune_pipe(
                        BufReader::new(input),
                        output,
                    )
                    .is_ok()
                    .then_some("packaged reader: locked view verified in Rune headless")
                }
                _ => None,
            };
            if let Some(marker) = passed {
                // Fixed marker only; the stdout channel is strictly NDJSON.
                eprintln!("{marker}");
                return std::process::ExitCode::SUCCESS;
            }
        }
    }
    eprintln!("packaged reader: isolated locked smoke failed");
    std::process::ExitCode::from(2)
}
