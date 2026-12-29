//! Tables of the configuration file with a name of their own, added and taken out by lines: a TOML file keeps the rest as a person
//! wrote it.

use std::path::Path;

use guacara::replace_file as replace;
use guacara::{Error, Settings};

use super::Fail;

/// Whether `name` can be written as a table's name with nothing around it.
pub(crate) fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// The file's name, which with its first line says its format.
fn file_name(path: &Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("guacara.cfg")
}

fn by_hand(path: &Path, what: &str) -> Fail {
    Fail::from(Error::Config {
        why: format!("{}: {what}: edit the file by hand", path.display()),
    })
}

/// The settings in the file as it is now, and its text; none of either when there is no file.
pub(crate) fn current(path: &Path) -> Result<(Settings, String), Fail> {
    if !path.exists() {
        return Ok((Settings::default(), String::new()));
    }
    let settings = Settings::from_file(path)?;
    let text = std::fs::read_to_string(path)?;
    Ok((settings, text))
}

/// Writes `text` once it is known to say exactly `wanted`, so an edit of lines never changes anything else.
fn write(path: &Path, text: &str, wanted: &Settings, name: &str) -> Result<(), Fail> {
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut read = Settings::from_slice(text.as_bytes(), file_name(path))?;
    read.make_absolute(dir);
    if read != *wanted {
        return Err(by_hand(
            path,
            &format!("the table of {name:?} cannot be edited"),
        ));
    }
    Ok(replace(path, text)?)
}

/// Adds the table `[<kind>.<name>]` with `lines`, each a key and its value as TOML writes it, at the end of the file. `insert`
/// makes the same change to the settings.
pub(crate) fn add(
    path: &Path,
    kind: &str,
    name: &str,
    lines: &[(&str, String)],
    insert: impl FnOnce(&mut Settings),
) -> Result<(), Fail> {
    let (mut settings, mut text) = current(path)?;
    insert(&mut settings);
    if !guacara::is_toml(text.as_bytes(), file_name(path))? {
        return Ok(settings.write_file(path)?);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(&format!("[{kind}.{name}]\n"));
    for (key, value) in lines {
        text.push_str(&format!("{key} = {value}\n"));
    }
    write(path, &text, &settings, name)
}

/// Takes the table `[<kind>.<name>]` out. `take` makes the same change to the settings, and says whether it was there: when it was
/// not, nothing is written.
pub(crate) fn remove(
    path: &Path,
    kind: &str,
    name: &str,
    take: impl FnOnce(&mut Settings) -> bool,
) -> Result<(), Fail> {
    let (mut settings, text) = current(path)?;
    if !take(&mut settings) {
        return Ok(());
    }
    if guacara::is_toml(text.as_bytes(), file_name(path))? {
        write(path, &without(&text, kind, name), &settings, name)
    } else {
        Ok(settings.write_file(path)?)
    }
}

/// `text` without the table `[<kind>.<name>]` and those of its rules: each header and the lines up to the next one.
fn without(text: &str, kind: &str, name: &str) -> String {
    let headers = [
        format!("[{kind}.{name}]"),
        format!("[[{kind}.{name}.rules]]"),
    ];
    let mut inside = false;
    text.split_inclusive('\n')
        .filter(|line| {
            let line = line.trim();
            if line.starts_with('[') {
                inside = headers
                    .iter()
                    .filter_map(|header| line.strip_prefix(header.as_str()))
                    .any(|rest| rest.is_empty() || rest.trim_start().starts_with('#'));
            }
            !inside
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# mine\n[cache]\nenabled = true # kept\n\n[peers.a] # one\nid = \"x\"\nsecrets = [\n  \"v/i\",\n]\n\n[peers.ab]\nid = \"y\"\n";

    #[test]
    fn a_table_is_taken_out_and_the_other_lines_stay() {
        let ruled = format!("{TEXT}\n[[peers.a.rules]]\non = \"work\"\ndeny = [\"full\"]\n");
        assert_eq!(
            without(&ruled, "peers", "a").trim_end(),
            without(TEXT, "peers", "a").trim_end()
        );
        let left = without(TEXT, "peers", "a");
        assert_eq!(
            left,
            "# mine\n[cache]\nenabled = true # kept\n\n[peers.ab]\nid = \"y\"\n"
        );
        assert_eq!(without(TEXT, "peers", "b"), TEXT);
    }

    #[test]
    fn a_name_needs_no_quotes() {
        assert!(is_name("lap-top_2"));
        for bad in ["", "a.b", "a b", "a]", "ñ", "a\n"] {
            assert!(!is_name(bad), "{bad:?}");
        }
    }
}
