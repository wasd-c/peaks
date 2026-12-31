#![forbid(unsafe_code)]

// Intentionally never enters Rune/window startup.
fn main() {
    #[cfg(windows)]
    {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if let [switch, name, extra @ ..] = args.as_slice()
            && switch == "--disposable-profile"
            && let Some(name) = name.to_str()
            && (extra.is_empty() || (extra.len() == 1 && extra[0] == "--locked-status"))
        {
            let status = !extra.is_empty();
            match peaks_rune::bridge_process::verify_packaged_fixture(name, status) {
                Ok(()) => {
                    if status {
                        println!(
                            "packaged demo: locked snapshot and read-only Riot badge verified"
                        );
                    } else {
                        println!("packaged demo: initial locked snapshot verified");
                    }
                    return;
                }
                Err(error) => {
                    eprintln!("packaged demo: {error}");
                    std::process::exit(2);
                }
            }
        }
    }
    eprintln!("Packaged smoke is for a staged disposable Windows profile only");
    std::process::exit(2);
}
