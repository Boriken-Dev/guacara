# `guacara-secrets-memory` — API header

Header-file-style reference for the `guacara-secrets-memory` crate: every public item with its signature, contract
and gotchas, so the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

No Cargo features. MSRV 1.89, edition 2024. A default build depends on `guacara-api` only. The crate forbids
`unsafe`. The crate root exports everything below; there are no public modules.

```rust
#[derive(Provider)]   // id "guacara_secrets_memory", name "Memory", config = MemorySettings
pub struct Memory { /* private */ }            // SecretProvider; Debug, Default
Memory::new() -> Memory                        // empty, never locked, offers no actions
impl TryFrom<MemorySettings> for Memory { type Error = ProviderError; }

pub struct MemorySettings { pub password: Option<Secret<String>>, pub items: Vec<SeedItem>, pub lend_seconds: u64 }
pub struct SeedItem { pub id: String, pub title: Option<String>, pub kind: String, pub hosts: Vec<String>,
                      pub fields: Vec<SeedField>, pub lendable: bool }
pub struct SeedField { pub name: String, pub value: Secret<String>, pub secret: bool }   // secret defaults to true

pub const CHECK_OUT: &str = "check_out";
pub const CHECK_IN: &str = "check_in";
pub const CHECKED_OUT: &str = "checked_out";
```

The settings derive `ToValue`, `FromValue`, `Schema`, `Debug`, `Clone`, `PartialEq`, `Eq` and `Default`
(`lend_seconds` 3600, everything else empty); an unknown key is refused. The password and every seed value are
sensitive in the schema and print as nothing.

`TryFrom` errors with a bad value for an item with no id, two items with one id, a field with no name, or
`lend_seconds` of 0. An empty `kind` means `login`.

## Behaviour

- **State.** Without a password the instance is never locked: `describe.can_lock` is false and `lock` and `unlock`
  answer unsupported. With one it starts locked; `unlock` with the password opens it; any other secret, or none, is
  a bad value that quotes nothing and leaves it locked; `lock` closes it. A locked instance answers `Locked` from
  read, list, write, remove and act (`needs_person` is set on a read), and `describe` and `state` still answer.
- **Items.** Ordered by id. `list` takes `query` (case-insensitive text in the id, title or a host), `after` and
  `limit` (default 100, at most 1000, at least 1); `next` is the last id of a full page that has more after it.
- **Read.** No fields named gives every field in stored order; fields named come in the order asked; an unknown
  item or field is `Missing` with no fields. A read answers `revision`, and `expires_in` to the caller who holds the
  item's check out.
- **Write.** Makes the item (kind `login`) when absent; fields not named stay. A new field is `password` of kind
  `password`, `url` of kind `url`, any other of kind `text`; `username`, `user` and `url` are not secret. Every
  write takes a new revision from one counter for the instance, so a removed and rewritten item never repeats one.
  `expect` that is not the item's revision, or any `expect` for an item that is not there, is `Conflict` with the
  revision held, and nothing changes. An empty item id or field name is a bad value.
- **Remove.** `Missing` for an item not there; `Conflict` for a stale `expect`.
- **Actions.** Only items with `lendable` offer them, and only an instance with such an item says `can_act`;
  otherwise `act` is unsupported. A lendable item offers `check_out` while free and `check_in` while lent, with
  status `checked_out` and `status_ends_in` while lent. `check_out` by the caller `who` that holds it renews it; by
  another is `Waiting` with the item. `caller.seconds` shortens a lease below `lend_seconds`. A lease ends by itself.
  `check_in` by the holder frees it; by another is `Refused`; of a free item is `Done`. An item not there is
  `Missing`, a non-lendable item `Refused`, and a name other than the two actions a bad value.
- **Reads are not gated by a check out**: any caller reads any item.

## Gotchas

- State lives in the instance: dropping it forgets everything, and two instances share nothing.
- The plugin library offers one provider; build instances from a configuration (`offer.instantiate`), there is no
  default instance.
