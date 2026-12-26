//! The public API at the real Argon2id cost: a file made, closed and opened again.

use std::path::PathBuf;

use guacara_sealed::{Cost, DEFAULT_COST, Error, NewSlot, SlotKind};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "guacara-sealed-public-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_file_made_at_the_default_cost_opens_again_with_its_password_or_its_key() {
    let scratch = Scratch::new("default");
    let path = scratch.0.join("store.sealed");
    let key = [3u8; 32];
    {
        let mut sealed =
            guacara_sealed::create(&path, NewSlot::password("passphrase", b"a real password"))
                .expect("made");
        sealed.write(b"kept between processes").expect("written");
        sealed.add_key("another store", &key).expect("a key slot");
    }
    assert!(matches!(
        guacara_sealed::create(&path, NewSlot::key("again", &key)),
        Err(Error::Exists)
    ));

    let locked = guacara_sealed::open(&path).expect("opened");
    let slots = locked.slots();
    assert_eq!(slots[0].kind, SlotKind::Password);
    assert_eq!(slots[0].cost, Some(DEFAULT_COST));
    assert_eq!(slots[1].kind, SlotKind::Key);
    assert!(matches!(
        locked.unlock_password(b"not the password"),
        Err(Error::Refused)
    ));
    let mut by_password = locked
        .unlock_password(b"a real password")
        .expect("the password opens it");
    assert_eq!(
        by_password.read().expect("read").as_slice(),
        b"kept between processes"
    );
    let mut by_key = locked.unlock_key(&key).expect("the key opens it");
    assert_eq!(
        by_key.read().expect("read").as_slice(),
        b"kept between processes"
    );
    assert_eq!(by_key.counter(), 2);
}

#[test]
fn the_costs_are_the_documented_ones() {
    let cost = |memory_kib, iterations, lanes| Cost {
        memory_kib,
        iterations,
        lanes,
    };
    assert_eq!(DEFAULT_COST, cost(64 * 1024, 3, 1));
    assert_eq!(guacara_sealed::FLOOR, cost(19 * 1024, 2, 1));
    assert_eq!(guacara_sealed::CEILING, cost(1024 * 1024, 32, 16));
}

#[cfg(unix)]
#[test]
fn the_file_and_its_lock_are_readable_by_their_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("mode");
    let path = scratch.0.join("store.sealed");
    let key = [5u8; 32];
    let mut sealed = guacara_sealed::create(&path, NewSlot::key("key", &key)).expect("made");
    sealed.write(b"payload").expect("written");
    for file in [path.clone(), scratch.0.join("store.sealed.lock")] {
        let mode = std::fs::metadata(&file)
            .expect("there")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{}", file.display());
    }
}
