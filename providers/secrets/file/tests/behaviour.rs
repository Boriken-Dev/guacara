//! What the file provider does beyond the contract: its states, its actions, its key, and two instances on one file.

mod support;

use core::time::Duration;
use std::thread;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use guacara_api::testing::NoHost;
use guacara_api::{
    Answer, Caller, Field, LockState, Locking, Looking, Outcome, Place, Placing, Reading,
    SecretProvider, VaultInfo, Vaulting, Writing, Written,
};
use guacara_secrets_file::{
    ADD_PASSWORD, CHANGE_PASSWORD, FileSettings, FileStore, PASSPHRASE, REMOVE_PASSWORD, SET_UP,
};

use support::{PASSWORD, Scratch, act, get, instance, made, map, put, state, unlock};

fn lock(store: &FileStore) {
    let lock = store
        .lock(Locking::default(), &NoHost)
        .expect("lock answers");
    assert_eq!(lock.state, LockState::Locked);
}

#[test]
fn a_missing_directory_makes_it_unavailable_and_a_missing_file_offers_set_up_or_is_unavailable() {
    let scratch = Scratch::new("states");
    let missing = scratch.0.join("no-such-directory");
    let nowhere = instance(&missing.join("nor-this").join("items.sealed"));
    assert_eq!(state(&nowhere).state, LockState::Unavailable);
    assert_eq!(get(&nowhere, "x").outcome, Outcome::Unavailable);
    let one_away = FileSettings::new(missing.join("items.sealed"));
    let one_away = FileStore::try_from(one_away).expect("built");
    assert_eq!(state(&one_away).state, LockState::Unavailable);

    let with_folder = instance(&missing.join("items.sealed"));
    assert_eq!(state(&with_folder).state, LockState::Locked);
    assert!(!missing.exists(), "asking makes nothing");
    let done = act(&with_folder, SET_UP, Some(map(&[("password", PASSWORD)])));
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(state(&with_folder).state, LockState::Unlocked);

    let offered = instance(&scratch.file());
    let lock = state(&offered);
    assert_eq!(lock.state, LockState::Locked);
    assert!(!lock.takes_secret, "set_up makes it, not a secret");
    assert_eq!(
        lock.actions
            .iter()
            .map(|action| action.name.as_str())
            .collect::<Vec<_>>(),
        [SET_UP]
    );
    assert!(lock.actions[0].form.is_some(), "set_up says what it takes");
    assert_eq!(unlock(&offered, Some(PASSWORD)).outcome, Outcome::Locked);

    let not_made = FileStore::try_from(FileSettings::new(scratch.file())).expect("built");
    assert_eq!(state(&not_made).state, LockState::Unavailable);
    assert_eq!(
        act(&not_made, SET_UP, Some(map(&[("password", PASSWORD)]))).outcome,
        Outcome::Unavailable
    );

    assert_eq!(
        act(&offered, SET_UP, Some(map(&[("password", PASSWORD)]))).outcome,
        Outcome::Done
    );
    let lock = state(&offered);
    assert_eq!(lock.state, LockState::Unlocked, "set_up leaves it open");
    let names: Vec<_> = lock
        .actions
        .iter()
        .map(|action| action.name.as_str())
        .collect();
    assert_eq!(names, [ADD_PASSWORD, CHANGE_PASSWORD, REMOVE_PASSWORD]);

    let other = FileStore::try_from(FileSettings::new(scratch.file())).expect("built");
    let lock = state(&other);
    assert_eq!(lock.state, LockState::Locked);
    assert!(lock.takes_secret);
    assert_eq!(
        act(&offered, SET_UP, Some(map(&[("password", "again")]))).outcome,
        Outcome::Conflict
    );
    assert_eq!(
        act(&other, SET_UP, Some(map(&[("password", "again")]))).outcome,
        Outcome::Conflict
    );
}

#[test]
fn items_persist_across_instances_and_the_password_opens_them() {
    let scratch = Scratch::new("persist");
    let path = scratch.file();
    let first = made(&path);
    assert_eq!(
        put(&first, "github", "ghp-marker-value", None).outcome,
        Outcome::Done
    );
    drop(first);

    let bytes = std::fs::read(&path).expect("read");
    assert!(
        !bytes
            .windows(16)
            .any(|window| window == b"ghp-marker-value"),
        "the value is not on disk in the clear"
    );

    let again = instance(&path);
    assert_eq!(get(&again, "github").outcome, Outcome::Locked);
    let wrong = unlock(&again, Some("not the password"));
    assert_eq!(wrong.outcome, Outcome::Refused);
    assert!(!wrong.why.unwrap_or_default().contains("not the password"));
    assert_eq!(
        unlock(&again, None).outcome,
        Outcome::Refused,
        "no secret does not open it"
    );
    assert_eq!(unlock(&again, Some(PASSWORD)).outcome, Outcome::Done);
    assert_eq!(
        get(&again, "github").fields[0].value.expose(),
        "ghp-marker-value"
    );
}

#[test]
fn passwords_are_added_changed_and_removed_but_never_the_last() {
    let scratch = Scratch::new("passwords");
    let path = scratch.file();
    let store = made(&path);
    put(&store, "item", "value", None);

    let add = |label: &str, password: &str| {
        act(
            &store,
            ADD_PASSWORD,
            Some(map(&[("label", label), ("password", password)])),
        )
    };
    assert_eq!(add("laptop", "second password").outcome, Outcome::Done);
    assert_eq!(
        add("laptop", "third password").outcome,
        Outcome::Conflict,
        "labels are one each"
    );
    let empty = store.act(
        {
            let mut request = guacara_api::Acting::default();
            request.action = ADD_PASSWORD.to_owned();
            request.input = Some(map(&[("label", "x"), ("password", "")]));
            request
        },
        &NoHost,
    );
    assert!(empty.is_err(), "an empty password is a bad value");

    let change = |current: &str, new: &str| {
        act(
            &store,
            CHANGE_PASSWORD,
            Some(map(&[("current", current), ("password", new)])),
        )
    };
    assert_eq!(change("wrong", "x").outcome, Outcome::Refused);
    assert_eq!(
        change("second password", "changed second").outcome,
        Outcome::Done
    );

    let remove = |label: &str| act(&store, REMOVE_PASSWORD, Some(map(&[("label", label)])));
    assert_eq!(remove("nobody").outcome, Outcome::Missing);
    assert_eq!(remove(PASSPHRASE).outcome, Outcome::Done);
    assert_eq!(
        remove("laptop").outcome,
        Outcome::Refused,
        "the last password stays"
    );

    let other = instance(&path);
    assert_eq!(unlock(&other, Some(PASSWORD)).outcome, Outcome::Refused);
    assert_eq!(
        unlock(&other, Some("second password")).outcome,
        Outcome::Refused
    );
    assert_eq!(
        unlock(&other, Some("changed second")).outcome,
        Outcome::Done
    );
    assert_eq!(get(&other, "item").fields[0].value.expose(), "value");
}

#[test]
fn a_key_opens_it_whenever_it_is_used_until_it_is_locked_by_hand() {
    let scratch = Scratch::new("key");
    let path = scratch.file();
    let store = made(&path);
    put(&store, "item", "value", None);
    drop(store);
    let key = [0x33; 32];
    guacara_sealed::open(&path)
        .and_then(|locked| locked.unlock_password(PASSWORD.as_bytes()))
        .and_then(|mut sealed| sealed.add_key("another store", &key))
        .expect("a key slot");

    let keyed = |key: &[u8]| {
        let mut settings = FileSettings::new(&path);
        settings.key = Some(STANDARD.encode(key).into());
        FileStore::try_from(settings)
    };
    assert!(keyed(&[1; 31]).is_err(), "a key is 32 bytes");
    let mut settings = FileSettings::new(&path);
    settings.key = Some("not base64!".to_owned().into());
    assert!(FileStore::try_from(settings).is_err());

    let store = keyed(&key).expect("built");
    assert_eq!(state(&store).state, LockState::Unlocked, "the key opens it");
    assert_eq!(get(&store, "item").fields[0].value.expose(), "value");
    lock(&store);
    assert_eq!(
        get(&store, "item").outcome,
        Outcome::Locked,
        "locked by hand, the key waits"
    );
    assert_eq!(unlock(&store, Some(PASSWORD)).outcome, Outcome::Done);

    let wrong = keyed(&[0x44; 32]).expect("built");
    let lock = state(&wrong);
    assert_eq!(
        lock.state,
        LockState::Locked,
        "a key that opens no slot leaves it locked"
    );
    assert!(lock.takes_secret);
}

/// An instance with a key that may make its file.
fn self_made(path: &std::path::Path, key: [u8; 32]) -> FileStore {
    let mut settings = FileSettings::new(path);
    settings.create = true;
    settings.key = Some(STANDARD.encode(key).into());
    FileStore::try_from(settings).expect("built")
}

#[test]
fn with_a_key_the_first_write_makes_the_file_and_nobody_types_a_password() {
    let scratch = Scratch::new("self-made");
    let path = scratch.0.join("folder").join("items.sealed");
    let store = self_made(&path, [0x55; 32]);
    assert_eq!(state(&store).state, LockState::Unlocked);
    assert_eq!(get(&store, "item").outcome, Outcome::Missing);
    assert!(!path.exists(), "asking makes nothing");
    assert_eq!(put(&store, "item", "value", None).outcome, Outcome::Done);

    let again = self_made(&path, [0x55; 32]);
    assert_eq!(get(&again, "item").fields[0].value.expose(), "value");
    let other = self_made(&path, [0x66; 32]);
    assert_eq!(get(&other, "item").outcome, Outcome::Locked);
    assert_eq!(put(&other, "item", "x", None).outcome, Outcome::Locked);
}

#[test]
fn set_up_with_a_key_makes_a_file_both_open() {
    let scratch = Scratch::new("both");
    let store = self_made(&scratch.file(), [0x55; 32]);
    let done = act(&store, SET_UP, Some(map(&[("password", PASSWORD)])));
    assert_eq!(done.outcome, Outcome::Done);
    assert_eq!(put(&store, "item", "value", None).outcome, Outcome::Done);
    let keyed = self_made(&scratch.file(), [0x55; 32]);
    assert_eq!(get(&keyed, "item").outcome, Outcome::Done);
    let typed = instance(&scratch.file());
    assert_eq!(unlock(&typed, Some(PASSWORD)).outcome, Outcome::Done);
}

#[test]
fn instances_with_one_key_that_make_the_file_at_once_lose_nothing() {
    let scratch = Scratch::new("made-at-once");
    let stores: Vec<FileStore> = (0..4)
        .map(|_| self_made(&scratch.file(), [0x55; 32]))
        .collect();
    thread::scope(|scope| {
        for (n, store) in stores.iter().enumerate() {
            scope.spawn(move || {
                let written = put(store, &format!("w{n}"), "value", None);
                assert_eq!(written.outcome, Outcome::Done);
            });
        }
    });
    for n in 0..stores.len() {
        assert_eq!(get(&stores[0], &format!("w{n}")).outcome, Outcome::Done);
    }
}

#[test]
fn it_locks_itself_after_locks_after_secs() {
    let scratch = Scratch::new("timeout");
    let path = scratch.file();
    drop(made(&path));
    let mut settings = FileSettings::new(&path);
    settings.locks_after_secs = Some(1);
    let store = FileStore::try_from(settings).expect("built");
    assert_eq!(unlock(&store, Some(PASSWORD)).outcome, Outcome::Done);
    let open = state(&store);
    assert!(open.locks_in.is_some_and(|seconds| seconds <= 1));
    thread::sleep(Duration::from_millis(1300));
    assert_eq!(state(&store).state, LockState::Locked);
    assert_eq!(get(&store, "x").outcome, Outcome::Locked);
}

#[test]
fn one_instance_sees_what_another_wrote_on_its_next_call() {
    let scratch = Scratch::new("two");
    let path = scratch.file();
    let a = made(&path);
    let b = instance(&path);
    assert_eq!(unlock(&b, Some(PASSWORD)).outcome, Outcome::Done);
    let written = put(&a, "shared", "from a", None);
    let seen = get(&b, "shared");
    assert_eq!(seen.fields[0].value.expose(), "from a");
    assert_eq!(seen.revision, written.revision);

    let revision = written.revision.as_deref();
    assert_eq!(put(&b, "shared", "from b", revision).outcome, Outcome::Done);
    let stale = put(&a, "shared", "from a again", revision);
    assert_eq!(
        stale.outcome,
        Outcome::Conflict,
        "a checks b's write, not its own memory"
    );
    assert_eq!(get(&a, "shared").fields[0].value.expose(), "from b");
}

#[test]
fn instances_writing_at_once_on_one_file_lose_no_update() {
    let scratch = Scratch::new("at-once");
    let path = scratch.file();
    drop(made(&path));
    const WRITERS: usize = 4;
    const EACH: usize = 8;
    let stores: Vec<FileStore> = (0..WRITERS)
        .map(|_| {
            let store = instance(&path);
            assert_eq!(unlock(&store, Some(PASSWORD)).outcome, Outcome::Done);
            store
        })
        .collect();
    thread::scope(|scope| {
        for (n, store) in stores.iter().enumerate() {
            scope.spawn(move || {
                for at in 0..EACH {
                    let written = put(store, &format!("w{n}-{at}"), "value", None);
                    assert_eq!(written.outcome, Outcome::Done);
                }
            });
        }
    });
    for n in 0..WRITERS {
        for at in 0..EACH {
            assert_eq!(
                get(&stores[0], &format!("w{n}-{at}")).outcome,
                Outcome::Done,
                "w{n}-{at} was lost"
            );
        }
    }
}

#[test]
fn after_lock_the_instance_holds_nothing_of_the_file() {
    let scratch = Scratch::new("after-lock");
    let path = scratch.file();
    let store = made(&path);
    put(&store, "item", "secret-marker", None);
    lock(&store);
    let shown = format!("{store:?}");
    assert!(!shown.contains("secret-marker"));
    assert!(!shown.contains(PASSWORD));
    assert_eq!(get(&store, "item").outcome, Outcome::Locked);
    assert_eq!(state(&store).state, LockState::Locked);
}

#[test]
fn a_file_re_keyed_elsewhere_locks_an_instance_that_held_the_old_key() {
    let scratch = Scratch::new("rekeyed");
    let path = scratch.file();
    let store = made(&path);
    put(&store, "item", "value", None);
    let mut sealed = guacara_sealed::open(&path)
        .and_then(|locked| locked.unlock_password(PASSWORD.as_bytes()))
        .expect("unlocked");
    sealed
        .rekey(&[guacara_sealed::NewSlot::password(
            PASSPHRASE,
            b"after the re-key",
        )])
        .expect("re-keyed");
    assert_eq!(get(&store, "item").outcome, Outcome::Locked);
    assert_eq!(
        unlock(&store, Some("after the re-key")).outcome,
        Outcome::Done
    );
    assert_eq!(get(&store, "item").fields[0].value.expose(), "value");
}

#[test]
fn an_older_copy_put_back_is_a_fault_that_serves_nothing_until_it_is_unlocked_again() {
    let scratch = Scratch::new("rolled-back");
    let path = scratch.file();
    let store = made(&path);
    put(&store, "item", "first-marker-value", None);
    let older = std::fs::read(&path).expect("read");
    put(&store, "item", "second-marker-value", None);
    std::fs::write(&path, &older).expect("an older copy put back");

    let mut request = Reading::default();
    request.item = "item".to_owned();
    let fault = store
        .read(request, &NoHost)
        .expect_err("an older copy is a fault");
    let words = format!("{fault:?} {fault}");
    assert!(words.contains("older copy"), "{words}");
    assert!(!words.contains("marker-value"), "never a value");

    lock(&store);
    assert_eq!(unlock(&store, Some(PASSWORD)).outcome, Outcome::Done);
    assert_eq!(
        get(&store, "item").fields[0].value.expose(),
        "first-marker-value",
        "unlocking again takes what is there"
    );
}

#[test]
fn a_write_waits_for_another_writers_lock_only_as_long_as_its_caller_allows() {
    let scratch = Scratch::new("busy");
    let path = scratch.file();
    let store = made(&path);
    let mut lock_name = path.as_os_str().to_owned();
    lock_name.push(".lock");
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_name)
        .expect("the lock file is beside the file");
    holder.lock().expect("held");

    let mut request = Writing::default();
    request.item = Some("item".to_owned());
    request.fields = vec![Field::new("password", "busy-marker-value")];
    request.caller.deadline_ms = Some(100);
    let started = std::time::Instant::now();
    let fault = store
        .write(request.clone(), &NoHost)
        .expect_err("a lock held past the deadline is a fault");
    assert!(started.elapsed() >= Duration::from_millis(100));
    let words = format!("{fault:?} {fault}");
    assert!(words.contains("locked by another writer"), "{words}");
    assert!(!words.contains("busy-marker-value"), "never a value");

    holder.unlock().expect("let go");
    assert_eq!(
        Written::from_answer(&store.write(request, &NoHost).expect("write answers"))
            .expect("a Written")
            .outcome,
        Outcome::Done
    );
}

/// The payload of a file written before items had places: one item, `old`, with no `places` key.
fn payload_without_places() -> Vec<u8> {
    use guacara_api::guatiao::value::wire;
    use guacara_api::guatiao::{List, Map, Value};
    let mut field = Map::new();
    field.set("name", "password");
    field.set("value", "old-secret");
    field.set("kind", "password");
    field.set("public", false);
    let mut fields = List::new();
    fields.push(Value::from(field));
    let mut item = Map::new();
    item.set("title", "Old");
    item.set("kind", "login");
    item.set("hosts", Value::from(List::new()));
    item.set("fields", Value::from(fields));
    item.set("revision", 1_u64);
    let mut items = Map::new();
    items.set("old", Value::from(item));
    let mut book = Map::new();
    book.set("revisions", 1_u64);
    book.set("made", 0_u64);
    book.set("items", Value::from(items));
    let mut bytes = Vec::new();
    wire::encode(&Value::from(book), &mut bytes).expect("encoded");
    bytes
}

#[test]
fn a_file_written_before_items_had_places_opens_with_its_items_at_the_top() {
    let scratch = Scratch::new("no-places");
    let path = scratch.file();
    drop(made(&path));
    let mut sealed = guacara_sealed::open(&path)
        .expect("opened")
        .unlock_password(PASSWORD.as_bytes())
        .expect("unlocked");
    sealed.write(&payload_without_places()).expect("written");
    drop(sealed);

    let store = instance(&path);
    assert_eq!(unlock(&store, Some(PASSWORD)).outcome, Outcome::Done);
    let mut looking = Looking::default();
    looking.item = "old".to_owned();
    let item = store
        .look(looking.clone(), &NoHost)
        .expect("answers")
        .item
        .expect("there");
    assert!(
        item.places.is_empty(),
        "an item with no places sits at the top"
    );
    assert_eq!(
        get(&store, "old").fields.len(),
        1,
        "its value reads as before"
    );

    let mut moving = Writing::default();
    moving.item = Some("old".to_owned());
    moving.places = Some(vec![Place::parse("Work/Servers")]);
    let written =
        Written::from_answer(&store.write(moving, &NoHost).expect("answers")).expect("a Written");
    assert_eq!(written.outcome, Outcome::Done);
    let item = store
        .look(looking, &NoHost)
        .expect("answers")
        .item
        .expect("there");
    assert_eq!(item.places, [Place::parse("Work/Servers")]);
    let mut placing = Placing::new(Caller::new("test"));
    placing.deep = true;
    let names: Vec<String> = store
        .places(placing, &NoHost)
        .expect("answers")
        .places
        .iter()
        .map(|info| info.place.to_string())
        .collect();
    assert_eq!(names, ["Work", "Work/Servers"]);
}

fn vault(store: &FileStore) -> VaultInfo {
    let mut told = store
        .vaults(Vaulting::default(), &NoHost)
        .expect("vaults answers");
    assert_eq!(told.outcome, Outcome::Done);
    assert_eq!(told.vaults.len(), 1);
    told.vaults.remove(0)
}

#[test]
fn a_copy_is_the_same_vault_until_either_of_the_two_is_changed() {
    let scratch = Scratch::new("copies");
    let path = scratch.file();
    let first = made(&path);
    assert_eq!(vault(&first).id, None, "nothing was saved yet");
    put(&first, "one", "1", None);
    let saved = vault(&first);
    assert!(saved.id.is_some() && saved.changed_at.is_some());

    let other = scratch.0.join("moved.sealed");
    std::fs::copy(&path, &other).expect("copied");
    let copy = instance(&other);
    let closed = vault(&copy);
    assert_eq!(closed.state, LockState::Locked);
    assert_eq!((closed.id, closed.revision), (None, None));
    unlock(&copy, Some(PASSWORD));
    assert!(vault(&copy).is_same(&saved));

    // One change in each: their counters are alike again, their contents are not.
    put(&first, "two", "2", None);
    put(&copy, "three", "3", None);
    let (here, there) = (vault(&first), vault(&copy));
    assert_eq!(here.id, there.id);
    assert!(!here.is_same(&there));
}
