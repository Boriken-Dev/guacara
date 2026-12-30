//! Reading the configuration file.
// The models are `#[non_exhaustive]`: assigning their fields is how a test builds one.
#![allow(clippy::field_reassign_with_default)]

use core::sync::atomic::{AtomicBool, Ordering};
use std::path::PathBuf;

use guacara::{Error, Settings};

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("guacara-config")
        .join(name);
    std::fs::create_dir_all(&dir).expect("a directory");
    dir
}

#[test]
fn toml_and_json_read_into_the_same_settings() {
    let dir = dir("formats");
    let toml = dir.join("a.toml");
    std::fs::write(
        &toml,
        "libraries = [\"plugins\"]\n[cache]\nenabled = true\nceiling = 60\n[instances.v]\nprovider = \"p\"\nunlock_with = \"secret:k/master#password\"\n[instances.v.settings]\nkey = \"x\"\n",
    )
    .unwrap();
    let json = dir.join("a.json");
    std::fs::write(
        &json,
        r#"{"libraries":["plugins"],"cache":{"enabled":true,"ceiling":60},"instances":{"v":{"provider":"p","unlock_with":"secret:k/master#password","settings":{"key":"x"}}}}"#,
    )
    .unwrap();
    let from_toml = Settings::from_file(&toml).unwrap();
    let from_json = Settings::from_file(&json).unwrap();
    assert_eq!(from_toml, from_json);
    assert!(from_toml.cache.enabled);
    assert_eq!(from_toml.cache.ceiling, 60);
    assert_eq!(
        from_toml.instances["v"]
            .unlock_with
            .as_ref()
            .unwrap()
            .to_string(),
        "secret:k/master#password"
    );
    // A relative library path is relative to the file, not to the working directory.
    assert_eq!(from_toml.libraries, [dir.join("plugins")]);
}

#[test]
fn a_socket_named_without_its_folder_is_beside_the_file() {
    let dir = dir("door");
    let door = |name: &str| {
        let path = dir.join("door.toml");
        std::fs::write(&path, format!("[serve]\ndoor = \"{name}\"\n")).unwrap();
        Settings::from_file(&path).unwrap().serve.door.unwrap()
    };
    let beside = format!("unix:{}", dir.join("s").display());
    assert_eq!(door("unix:s"), beside);
    assert_eq!(door("unix:/run/s"), "unix:/run/s");
    assert_eq!(door("pipe:s"), "pipe:s");
}

#[test]
fn defaults_hold_when_a_file_says_nothing() {
    let path = dir("empty").join("e.toml");
    std::fs::write(&path, "").unwrap();
    let settings = Settings::from_file(&path).unwrap();
    assert!(settings.instances.is_empty() && !settings.cache.enabled);
}

#[test]
fn an_unknown_key_a_bad_reference_and_a_missing_file_are_refused_without_quoting_values() {
    let dir = dir("refused");
    for (name, text) in [
        ("unknown.toml", "[cache]\nenabeld = true\n"),
        (
            "bad-ref.toml",
            "[instances.v]\nprovider = \"p\"\nunlock_with = \"TOPSECRETVALUE\"\n",
        ),
        ("type.toml", "[cache]\nceiling = \"TOPSECRETVALUE\"\n"),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        let error = Settings::from_file(&path).expect_err(name);
        assert!(matches!(error, Error::Config { .. }), "{name}");
        assert!(
            !error.to_string().contains("TOPSECRETVALUE"),
            "{name}: {error}"
        );
    }
    assert!(Settings::from_file(&dir.join("absent.toml")).is_err());
}

#[test]
fn an_instances_settings_are_never_printed() {
    let path = dir("debug").join("d.toml");
    std::fs::write(
        &path,
        "[instances.v]\nprovider = \"p\"\n[instances.v.settings]\npassword = \"TOPSECRETVALUE\"\n",
    )
    .unwrap();
    let settings = Settings::from_file(&path).unwrap();
    assert!(!format!("{settings:?}").contains("TOPSECRETVALUE"));
}

#[test]
fn settings_written_to_a_file_read_back_the_same_in_both_formats() {
    let dir = dir("written");
    let read = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        Settings::from_file(&path).unwrap()
    };
    let settings = read(
        "source.toml",
        "[cache]\nenabled = true\n[instances.v]\nprovider = \"p\"\nunlock_with = \"secret:k/master#password\"\n[instances.v.settings]\nkey = \"x\"\nlist = [1, 2]\n[instances.v.settings.nested]\nflag = true\n[instances.w]\nprovider = \"q\"\n",
    );
    for name in ["out.toml", "out.json", "folder/made/out.toml"] {
        let path = dir.join(name);
        settings.write_file(&path).unwrap();
        assert_eq!(Settings::from_file(&path).unwrap(), settings, "{name}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with('\n') && !text.contains('\r'), "{name}");
        assert!(!path.with_file_name(".out.toml.new").exists());
    }
    // A second write replaces the first whole.
    let path = dir.join("out.toml");
    Settings::default().write_file(&path).unwrap();
    assert_eq!(Settings::from_file(&path).unwrap(), Settings::default());
}

/// It names where secrets are kept: no other account of the computer reads it, unless its owner said so.
#[cfg(unix)]
#[test]
fn a_file_made_new_is_its_owners_alone_and_one_that_is_there_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = dir("private");
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let (written, changed) = (dir.join("written.cfg"), dir.join("changed.cfg"));
    for path in [&written, &changed] {
        let _ = std::fs::remove_file(path);
    }
    // Settings with nothing in them make no file.
    let mut settings = Settings::default();
    settings.cache.enabled = true;
    settings.write_file(&written).unwrap();
    Settings::change_file(&changed, |settings| settings.libraries.push("a.so".into())).unwrap();
    assert_eq!((mode(&written), mode(&changed)), (0o600, 0o600));
    std::fs::set_permissions(&written, std::fs::Permissions::from_mode(0o644)).unwrap();
    Settings::change_file(&written, |settings| settings.libraries.push("a.so".into())).unwrap();
    assert_eq!(mode(&written), 0o644);
}

#[test]
fn a_file_is_read_while_it_is_replaced() {
    let path = dir("replaced").join("guacara.cfg");
    let mut settings = Settings::default();
    settings.cache.enabled = true;
    settings.write_file(&path).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    assert_eq!(Settings::from_file(&path).as_ref(), Ok(&settings));
                }
            });
        }
        let written: Vec<_> = (0..300).map(|_| settings.write_file(&path)).collect();
        done.store(true, Ordering::Relaxed);
        assert!(written.iter().all(Result::is_ok), "{written:?}");
    });
}

#[test]
fn a_path_the_file_writes_relative_stays_so_while_it_is_the_same_place() {
    let folder = dir("relative");
    let path = folder.join("guacara.cfg");
    let elsewhere = folder.join("elsewhere.lib");
    let shown = elsewhere.display();
    std::fs::write(
        &path,
        format!(
            "libraries = ['sub/one.lib', '{shown}']\n[cache.file]\npath = 'cache.sealed'\n[serve]\nidentity = 'me.pem'\ndoor = 'unix:s'\n"
        ),
    )
    .unwrap();
    let mut settings = Settings::from_file(&path).unwrap();
    assert_eq!(settings.serve.identity, Some(folder.join("me.pem")));
    settings.serve.programs_in_app = true;
    settings.write_file(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let written = Settings::from_slice(&bytes, "guacara.cfg").unwrap();
    assert_eq!(written.libraries, [PathBuf::from("sub/one.lib"), elsewhere]);
    assert_eq!(
        written.cache.file.unwrap().path,
        PathBuf::from("cache.sealed")
    );
    assert_eq!(written.serve.identity, Some(PathBuf::from("me.pem")));
    assert_eq!(written.serve.door.as_deref(), Some("unix:s"));
    assert_eq!(Settings::from_file(&path).unwrap(), settings);

    // Another place is written whole.
    settings.serve.identity = Some(folder.join("sub").join("me.pem"));
    settings.write_file(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let written = Settings::from_slice(&bytes, "guacara.cfg").unwrap();
    assert_eq!(written.serve.identity, settings.serve.identity);
}

#[test]
fn a_file_keeps_the_format_its_first_line_names() {
    let path = dir("first-line").join("guacara.cfg");
    let mut settings = Settings::default();
    settings.cache.enabled = true;
    for (held, first) in [
        ("#!json\n{}\n", "#!json\n{"),
        ("#!/usr/bin/env json\r\n{}\r\n", "#!/usr/bin/env json\n{"),
        ("#!toml\n", "#!toml\n"),
        ("", ""),
    ] {
        std::fs::write(&path, held).unwrap();
        assert_eq!(Settings::from_file(&path).unwrap(), Settings::default());
        settings.write_file(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(first), "{text}");
        assert_eq!(text.starts_with("#!"), held.starts_with("#!"), "{text}");
        assert_eq!(text.contains("[cache]"), !held.contains("json"), "{text}");
        assert_eq!(Settings::from_file(&path).unwrap(), settings);
    }
    // One that cannot be read is not written over.
    std::fs::write(&path, "#!ini\nmine\n").unwrap();
    assert!(settings.write_file(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "#!ini\nmine\n");
}

#[test]
fn what_a_person_wrote_stays_when_a_setting_changes() {
    let path = dir("in-place").join("guacara.cfg");
    let held = "# mine\nlibraries = [ 'one.lib' ] # kept\n\n[instances.b] # first\nprovider = 'p'\n\n[instances.a]\nprovider = \"q\"\n[instances.a.settings]\nkey = 'x' # why\nother = 1\n\n# the cache\n[cache]\nceiling = 60\n";
    std::fs::write(&path, held).unwrap();
    let mut settings = Settings::from_file(&path).unwrap();
    settings.write_file(&path).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), held);

    settings.cache.enabled = true;
    let a = settings.instances.get_mut("a").unwrap();
    a.settings.set("key", "y");
    settings.instances.remove("b");
    settings.write_file(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        text,
        "# mine\nlibraries = [ 'one.lib' ] # kept\n\n[instances.a]\nprovider = \"q\"\n[instances.a.settings]\nkey = \"y\" # why\nother = 1\n\n# the cache\n[cache]\nceiling = 60\nenabled = true\n"
    );
    assert_eq!(Settings::from_file(&path).unwrap(), settings);
}

#[test]
fn changes_made_at_the_same_time_are_all_kept() {
    let path = dir("together").join("guacara.cfg");
    let _ = std::fs::remove_file(&path);
    std::thread::scope(|scope| {
        for one in 0..4 {
            let path = &path;
            scope.spawn(move || {
                for two in 0..5 {
                    let place = PathBuf::from(format!("{one}-{two}.lib"));
                    Settings::change_file(path, |settings| settings.libraries.push(place)).unwrap();
                }
            });
        }
    });
    assert_eq!(Settings::from_file(&path).unwrap().libraries.len(), 20);

    // One that cannot be read is not written over.
    std::fs::write(&path, "[cache]\nenabeld = true\n").unwrap();
    assert!(Settings::change_file(&path, |settings| settings.libraries.clear()).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[cache]\nenabeld = true\n"
    );
}

#[test]
fn a_new_table_says_only_what_is_no_default() {
    let path = dir("new-table").join("guacara.cfg");
    let _ = std::fs::remove_file(&path);
    let mut peer = guacara::PeerSettings::default();
    peer.id = "x".to_owned();
    peer.access = guacara::Access::Read;
    Settings::change_file(&path, |settings| {
        settings.peers.insert("desk".to_owned(), peer);
    })
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "[peers.desk]\nid = \"x\"\naccess = \"read\"\n"
    );
}

#[test]
fn the_file_is_in_a_folder_of_its_own() {
    if let Ok(path) = Settings::default_path() {
        assert!(path.ends_with("guacara/guacara.cfg"), "{}", path.display());
    }
}
