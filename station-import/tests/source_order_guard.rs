//! The guard of musicindex ADR 0150 R-SOURCEORDER-3: musicindex-lib owns the
//! sequence of the media sources of an item. No crate of this workspace
//! selects an enclosure.

use std::fs;
use std::path::{Path, PathBuf};

/// Each name that gives one enclosure of an item to the code that reads it.
const CHOICE_NAMES: [&str; 5] = [
    "mp3_url",
    "enclosure_url",
    "enclosure_type",
    "alternate_enclosures",
    "IngestAlternateEnclosure",
];

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("read folder") {
        let path = entry.expect("folder entry").path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn no_source_file_selects_an_enclosure() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace folder");
    let mut files = Vec::new();
    rust_files(&workspace.join("src"), &mut files);
    for entry in fs::read_dir(workspace).expect("read workspace") {
        let source = entry.expect("workspace entry").path().join("src");
        if source.join("lib.rs").is_file() || source.join("main.rs").is_file() {
            rust_files(&source, &mut files);
        }
    }
    assert!(
        files
            .iter()
            .any(|file| file.ends_with("station-import/src/lib.rs")),
        "the guard did not find the source files of the workspace"
    );
    let mut found = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read source file");
        for (number, line) in text.lines().enumerate() {
            if CHOICE_NAMES.iter().any(|name| line.contains(name)) {
                found.push(format!(
                    "{}:{}: {}",
                    file.display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "musicindex ADR 0150 R-SOURCEORDER-3: musicindex-lib owns the choice of an enclosure.\n\
         Get the sources from `track_candidates` or `ResolvedItem::candidates` of musicindex-fetch, \
         and try each source in that sequence.\n{}",
        found.join("\n")
    );
}
