//! Visible synthetic Reader, launched only by the explicit QA supervisor.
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
            let result = match mode.as_deref() {
                Some(flag) if flag == OsStr::new("--stdio-synthetic-dev-reader") => {
                    peaks_rune::product_bridge::run_dev_reader_pipe(BufReader::new(input), output)
                }
                Some(flag) if flag == OsStr::new("--stdio-synthetic-dev-reader-headless") => {
                    peaks_rune::product_bridge::smoke_dev_reader_pipe(BufReader::new(input), output)
                }
                _ => return std::process::ExitCode::from(2),
            };
            if result.is_ok() {
                return std::process::ExitCode::SUCCESS;
            }
        }
    }
    std::process::ExitCode::from(2)
}
