//! No provider is named outside its own folder and this crate: not in the contract, the library, the command, what the
//! app asks, the app or the browser's extension. What they must know of a provider, the provider says.

use std::path::{Path, PathBuf};

/// Where a provider's name would be a rule for it, and the endings of the files that hold code there.
const PLACES: [(&str, &str); 10] = [
    ("crates/guacara-api/src", "rs"),
    ("crates/guacara/src", "rs"),
    ("crates/guacara-cli/src", "rs"),
    ("crates/guacara-app/src", "rs"),
    ("crates/guacara-browser/src", "rs"),
    ("crates/guacara-native/src", "rs"),
    ("app/lib", "dart"),
    ("crates/guacara-web/src", "rs"),
    ("clients/browser/src", "js"),
    ("clients/browser/ui", "js"),
];

fn files(dir: &Path, ending: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("the folder is there") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files(&path, ending, found);
        } else if path.extension().is_some_and(|own| own == ending) {
            found.push(path);
        }
    }
}

#[test]
fn no_provider_is_named_outside_its_own_folder() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    // A name in quotes is an id; `system` and `file` are also words of a theme and of a field's kind.
    let ids = [
        "guacara_secrets_",
        "bitwarden",
        "vaultwarden",
        "\"remote\"",
        "'remote'",
        "'file'",
        "\"temporary\"",
        "'temporary'",
        "id == \"file\"",
    ];
    let mut named = Vec::new();
    for (place, ending) in PLACES {
        let mut found = Vec::new();
        files(&root.join(place), ending, &mut found);
        assert!(!found.is_empty(), "{place} holds no .{ending}");
        for file in found {
            let text = std::fs::read_to_string(&file).expect("it is text");
            for (number, line) in text.lines().enumerate() {
                let line = line.to_lowercase();
                if ids.iter().any(|id| line.contains(id)) {
                    named.push(format!(
                        "{}:{}: {}",
                        file.display(),
                        number + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    assert!(
        named.is_empty(),
        "a provider is named:\n{}",
        named.join("\n")
    );
}
