use std::{
    collections::HashMap,
    env, fs,
    io::{BufWriter, Write},
    path::PathBuf,
};

fn main() {
    if env::var_os("CARGO_FEATURE_DEV_VAULT").is_none() {
        return;
    }
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../src/renderer/assets");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let compact = env::var_os("CARGO_FEATURE_COMPACT_ART").is_some();
    if compact {
        let script = "../../scripts/prepare_rune_art.py";
        println!("cargo:rerun-if-changed={script}");
        println!("cargo:rerun-if-env-changed=PEAKS_ART_PYTHON");
        let python = env::var_os("PEAKS_ART_PYTHON").unwrap_or_else(|| {
            if cfg!(windows) {
                "../../.venv/Scripts/python.exe"
            } else {
                "../../.venv/bin/python"
            }
            .into()
        });
        let status = std::process::Command::new(python)
            .arg(script)
            .arg(out.join("art"))
            .status()
            .expect("compact-art requires the Rune Python environment with Pillow");
        assert!(status.success(), "Rune artwork preparation failed");
    }
    let mut files = Vec::new();
    for folder in [
        "profiles/champions",
        "profiles/tft-library",
        "profiles/tft-units",
        "profiles/tft",
        "account-icons/valorant-cards",
    ] {
        let dir = root.join(folder);
        println!("cargo:rerun-if-changed={}", dir.display());
        for f in fs::read_dir(dir).unwrap() {
            let f = f.unwrap();
            let name = f.file_name().into_string().unwrap();
            if !name.ends_with(".webp") && !name.ends_with(".png") {
                continue;
            }
            if folder == "profiles/tft"
                && !["tft-trait", "tft-item", "tft-champion"]
                    .iter()
                    .any(|s| name.starts_with(s))
            {
                continue;
            }
            let path = if compact
                && ((folder == "profiles/tft-units" && name.ends_with(".png"))
                    || (folder == "account-icons/valorant-cards" && name.ends_with("-card.webp")))
            {
                out.join("art/src/renderer/assets")
                    .join(folder)
                    .join(format!("{name}.bin"))
            } else {
                f.path()
            };
            files.push((
                format!("{}/{name}", folder.rsplit('/').next().unwrap()),
                path,
            ));
        }
    }
    files.sort();
    let mut index = BufWriter::new(fs::File::create(out.join("art-index.rs")).unwrap());
    let mut pack = BufWriter::new(fs::File::create(out.join("art.bin")).unwrap());
    writeln!(index, "&[").unwrap();
    let mut offset = 0;
    let mut offsets = HashMap::new();
    for (name, path) in files {
        let data = fs::read(path).unwrap();
        // Distinct IDs can share an identical payload. Keep every search key.
        let start = *offsets.get(&data).unwrap_or(&offset);
        writeln!(index, "({name:?},{start},{}),", data.len()).unwrap();
        if start == offset {
            pack.write_all(&data).unwrap();
            offset += data.len();
            offsets.insert(data, start);
        }
    }
    writeln!(index, "]").unwrap();
    index.flush().unwrap();
    pack.flush().unwrap();
}
