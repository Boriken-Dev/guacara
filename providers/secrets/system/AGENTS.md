# `guacara-secrets-system` — API header

Header-file-style reference for the `guacara-secrets-system` crate: every public item with its signature, contract
and gotchas, so the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

No Cargo features. MSRV 1.89, edition 2024. A default build depends on `guacara-api`, `percent-encoding`, `zeroize`
and `keyring-core`, and on one store crate for the system it is built for: `windows-native-keyring-store`,
`apple-native-keyring-store` or `zbus-secret-service-keyring-store`. The crate forbids `unsafe`. The crate root
exports everything below; there are no public modules.

```rust
#[derive(Provider)]   // id "system", name "System store", config = SystemSettings
pub struct System { /* private */ }            // SecretProvider; Debug
impl TryFrom<SystemSettings> for System { type Error = ProviderError; }

pub struct SystemSettings { pub service: String }   // Default: "guacara"; ToValue, FromValue, Schema, Debug, Clone, PartialEq, Eq
pub const NO_REAL_STORE: &str = "GUACARA_NO_REAL_STORE";
```

`SystemSettings` refuses an unknown key. `TryFrom` is a bad value for a `service` that is empty once trimmed, holds a
control character or is over 64 characters once escaped. Building an instance opens nothing: the store is opened on
the first call that needs it.

## Slots

| Slot | Answer |
| --- | --- |
| `describe` | title `System store`; `can_look` and `can_write` true; `can_list` true where the system's store can name its entries (Windows, macOS, Linux with D-Bus) and false elsewhere; `can_lock` and `can_act` false. Never opens the store |
| `state` | `Unlocked` when the store answers; `Locked` with `takes_secret: false` when it refuses access; `Unavailable` with a why when there is no store, the variable below is set, or it did not answer |
| `read`, `look` | one item; `Missing` for one not there; `unless_revision` answers `unchanged` |
| `list` | items by id, a page at a time (default 100, most 1000), `query` loose over id, title and hosts, `host` equal to one host without regard to case; unsupported when `can_list` is false |
| `write` | makes or changes an item; `Written::item` is its id; a new id is `item-<32 hex digits>` |
| `remove` | `Missing` for an item not there |
| `lock`, `unlock`, `act` | unsupported |

Every slot that needs the store answers, as data and never a fault: `Locked` with `needs_person` (the store is locked,
and only a person at the system can open it), `Unavailable` (no store, or refused: see below), `Unreachable` (the
store did not answer just now) or `Refused` (the store refused an entry). A fault (`internal`) is an entry the store
holds under this service that is not one this provider wrote. A `why` never quotes the system's own words.

## Behaviour

- **Items.** An item is a `kind` (default `login`), a `title`, `hosts` and fields in order. A field is kept with its
  kind (from its name when the request names none: `password`, `url`, `totp`, `totp_seed`, else `text`), `public` and
  `encoding`. No field named reads the main field: `password`, else the first secret field; never a `totp_seed` or a
  `key`. Fields not named by a write stay; `drop` takes fields away; `hosts` absent leaves them, a list replaces
  them, an empty list clears them. `options` is a bad value.
- **Revisions.** One counter of the service, in the store; every write takes the next number. It is never a digest of
  a value, never repeats while the service holds an item, and survives a removed item written again. Removing the
  last item takes the counter away (where the store can list), so a service that is empty leaves nothing behind and
  its revisions start at 1 again with the next first write; a store that cannot list keeps the counter. `expect` and `create_only` are checked with the
  write under a lock file shared by every process using the service: `Conflict` with the revision held, nothing
  changed.
- **Entries.** Under the escaped service: `h/<id>` (the head: revision, chunk count, length), `c/<id>/<revision>/<n>`
  (the record in Guatiao's wire encoding, in chunks of 2,048 bytes) and `n/revision`. The service and the id are
  percent-escaped except letters, digits, `-` and `_`. An id is at most 200 characters once escaped (a bad value for a
  write, `Missing` for a read). A write puts the chunks, then the head, then takes the old chunks away.
- **The lock file.** `<escaped service>.lock` in `%LOCALAPPDATA%\guacara`, `~/Library/Application Support/guacara` or
  `$XDG_DATA_HOME/guacara` (else `~/.local/share/guacara`; the temporary directory when none is known). It is empty.
  A writer waits up to 15 seconds for another, then answers `Unreachable`.
- **Locked.** The provider cannot lock or unlock the store. On the Secret Service a call on a locked collection asks
  the system for its own prompt and waits for it, so call from a thread of your own.
- **Refusing the real store.** In a test process of this crate, and in any process with `GUACARA_NO_REAL_STORE=1`,
  every slot that needs the store answers `Unavailable`; `describe` still answers.

## Gotchas

- Entries other programs wrote under the same service are not listed; give each installation a service of its own.
- A service that contains a `.` or `/` is escaped, so it differs from the same text in another tool's entries.
- State lives in the system's store: two instances with one `service` share it.
- The plugin library offers one provider; build instances from a configuration, there is no default instance.
