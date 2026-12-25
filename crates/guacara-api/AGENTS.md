# `guacara-api` — API header

Header-file-style reference for the `guacara-api` crate: every public item with its signature, contract and
gotchas, so the crate can be used without reading its source. It ships inside the package and is self-contained.
Development documentation lives with the source at <https://github.com/Boriken-Dev/guacara>.

| Feature | Adds | Default |
| --- | --- | --- |
| `testing` | `testing::{NoHost, Setup, suite}` | off |

MSRV 1.89, edition 2024. `no_std` with `alloc`. A default build depends on `guatiao` (feature `provider`) and
`percent-encoding`. The crate forbids `unsafe`.

Imports: the root re-exports `guatiao` (a provider names Guatiao only through it), `Answer`, `Host`,
`SecretProvider`, every model, `Reference`, `ReferenceError`, `PREFIX` and `KINDS`. Public modules: `answer`,
`error`, `kinds`, `model`, `reference` and, with `testing`, `testing`.

Every model derives `ToValue`, `FromValue`, `Schema` and `Debug`; each is `#[non_exhaustive]` and every field but a
`Field`'s and an `EnvVar`'s has a default, so a model is built with `new`, `of`, `not` or `Default` and its fields
are assigned. Models grow by fields that default. Every secret is a `Secret<String>`: it prints as `[redacted]`,
its schema is sensitive and it is wiped when dropped. `Debug` of no model prints a value.

## Constants (crate root)

```rust
pub const PREFIX: &str = "guacara";
pub const KINDS: &[guatiao::library::kind::Describe];  // both kinds, for kind_document(KINDS)
```

| Kind | `NAME` | `OBJECT` | `FLOOR_HASH` |
| --- | --- | --- | --- |
| `dyn SecretProvider` | `guacara_secrets` | no | 422400643 |
| `dyn Host` | `guacara_host` | yes | 557659212 |

A kind grows by appending slots with a default body; any other change to a signature or a slot's place changes the
hash and every built provider is refused at load.

## The kinds (`guacara_api::kinds`)

Every call blocks: a host calls from a thread of its own. A slot marked sensitive answers a `Value` built in
wiped memory.

```rust
#[guatiao::kind(object, name = "guacara_host")]
pub trait Host: Send + Sync {
    #[sensitive] fn run(&self, run: Run) -> Result<Value, ProviderError>; // a Ran as a Value; required
}

#[guatiao::kind(name = "guacara_secrets")]
pub trait SecretProvider: Send + Sync {
    fn describe(&self) -> Result<ProviderInfo, ProviderError>;                       // required; cheap, stable
    #[sensitive] fn read(&self, request: Reading, host: &dyn Host) -> Result<Value, ProviderError>; // a Read; required
    fn state(&self, host: &dyn Host) -> Result<Lock, ProviderError>;                 // default: unlocked
    #[sensitive] fn unlock(&self, request: Unlocking, host: &dyn Host) -> Result<(), ProviderError>; // default: unsupported
    fn lock(&self, host: &dyn Host) -> Result<Lock, ProviderError>;                  // default: unsupported
    fn list(&self, request: Listing, host: &dyn Host) -> Result<Listed, ProviderError>; // default: unsupported
    #[sensitive] fn write(&self, request: Writing, host: &dyn Host) -> Result<Value, ProviderError>; // a Written; default: unsupported
    fn remove(&self, request: Removing, host: &dyn Host) -> Result<Written, ProviderError>; // default: unsupported
    #[sensitive] fn act(&self, request: Acting, host: &dyn Host) -> Result<Value, ProviderError>; // an Acted; default: unsupported
}
```

Slot order is as listed. One instance is one configuration of one provider. What is not a fault is an `Outcome` in
the answer; a `ProviderError` is a fault. A provider never opens a prompt and never waits for a person. A slot a
provider does not offer answers `unsupported`; `describe`'s `can_*` flags say which, and the contract suite holds
the two to agree. An unlock with a wrong secret is a bad value that leaves the provider locked.

## Models (`guacara_api::model`)

```rust
pub enum Outcome { Done /* default */, Missing, Locked, Unavailable, Waiting, Refused, Conflict, NeedsInput } // non_exhaustive, snake_case
pub enum LockState { Unlocked /* default */, Locked, Unavailable }                                           // non_exhaustive, snake_case

pub struct Caller { pub who: String, pub purpose: Option<String>, pub seconds: Option<u64>, pub attended: bool }
Caller::new(who: impl Into<String>) -> Caller

pub struct ProviderInfo { pub title: String, pub description: Option<String>,
                          pub can_list: bool, pub can_write: bool, pub can_lock: bool, pub can_act: bool }
ProviderInfo::new(title: impl Into<String>) -> ProviderInfo      // reads only

pub struct Lock { pub state: LockState, pub why: Option<String>, pub takes_secret: bool, pub locks_in: Option<u64> }
Lock::unlocked() -> Lock;  Lock::locked(why, takes_secret: bool) -> Lock;  Lock::unavailable(why) -> Lock

pub struct Unlocking { pub secret: Option<Secret<String>>, pub caller: Caller }

pub struct Field { pub name: String, pub value: Secret<String> }   // both required keys
Field::new(name: impl Into<String>, value: impl Into<String>) -> Field
pub struct FieldInfo { pub name: String, pub kind: String, pub secret: bool }
FieldInfo::new(name, kind, secret: bool) -> FieldInfo
pub struct ActionInfo { pub name: String, pub title: Option<String>, pub form: Option<Value>, pub needs_approval: bool }
pub struct ItemInfo { pub id: String, pub title: Option<String>, pub kind: String, pub fields: Vec<FieldInfo>,
                      pub hosts: Vec<String>, pub revision: Option<String>, pub status: Option<String>,
                      pub status_ends_in: Option<u64>, pub actions: Vec<ActionInfo>, pub foreign: bool }
ItemInfo::new(id: impl Into<String>, kind: impl Into<String>) -> ItemInfo

pub struct Listing { pub query: Option<String>, pub after: Option<String>, pub limit: Option<u32>, pub caller: Caller }
pub struct Listed  { pub outcome: Outcome, pub why: Option<String>, pub items: Vec<ItemInfo>, pub next: Option<String> }

pub struct Reading { pub item: String, pub fields: Vec<String>, pub caller: Caller }
pub struct Read { pub outcome: Outcome, pub why: Option<String>, pub fields: Vec<Field>, pub revision: Option<String>,
                  pub expires_in: Option<u64>, pub ask_again_in: Option<u64>, pub needs_person: bool }
Read::of(fields: Vec<Field>) -> Read;  Read::not(outcome: Outcome, why: impl Into<String>) -> Read

pub struct Writing  { pub item: String, pub fields: Vec<Field>, pub expect: Option<String>, pub caller: Caller }
pub struct Removing { pub item: String, pub expect: Option<String>, pub caller: Caller }
pub struct Written  { pub outcome: Outcome, pub why: Option<String>, pub revision: Option<String> }

pub struct Acting { pub item: String, pub action: String, pub input: Option<Value> /* sensitive */,
                    pub token: Option<String>, pub caller: Caller }
pub struct Acted  { pub outcome: Outcome, pub why: Option<String>, pub item: Option<ItemInfo>,
                    pub form: Option<Value>, pub token: Option<String> }

pub struct EnvVar { pub name: String, pub value: Secret<String> }   // both required keys
EnvVar::new(name, value) -> EnvVar
pub struct Run { pub program: String, pub args: Vec<String>, pub env: Vec<EnvVar>,
                 pub input: Option<Secret<String>>, pub timeout_ms: Option<u64> }
Run::new(program: impl Into<String>, args: Vec<String>) -> Run
pub struct Ran { pub status: Option<i32>, pub output: Secret<String>, pub error: Secret<String> }
```

- `read`: `fields` empty asks for the provider's default fields; the answer's `fields` are in the order asked and
  present only when `outcome` is `Done`. A field the item lacks, or an item that is not there, is `Missing`.
- `write`: fields not named stay; the item is made when absent. `expect` names the revision being replaced: a
  provider holding another answers `Conflict` and leaves the value. `remove` checks `expect` the same way, and
  answers `Missing` for an item that is not there.
- `list`: names, kinds and states, never a value. `after` is the previous page's `next`; `next` is absent at the end.
- `act`: `outcome` `Waiting` when somebody else must act first, `NeedsInput` with `form` and `token` when the caller
  must give more. `Acted::item` is the item as it stands after.
- `Caller::seconds` is how long the caller means to use what it gets; `expires_in` and `status_ends_in` are seconds
  from now.
- `Acting::input` is a bare `Value` marked sensitive in the schema; the slot is `#[sensitive]`.

## Answers (`guacara_api::answer`)

```rust
pub trait Answer: ToValue + FromValue + Sized {
    fn to_answer(&self) -> Result<Value, ProviderError>;              // built in Alloc::wiping()
    fn from_answer(answer: &Value) -> Result<Self, ProviderError>;    // bad value, quoting nothing, when it is not Self
}
// implemented for Read, Written, Acted, Ran
```

A provider returns `model.to_answer()` from a sensitive slot; a host reads the `Value` with `from_answer`. A request
needs no helper: it is passed as its model.

## References (`guacara_api::reference`)

```rust
pub const SCHEME: &str = "secret";
pub struct Reference { /* private */ }                // Debug, Clone, PartialEq, Eq, Hash, Display, FromStr
Reference::new(instance: impl Into<String>, item: impl Into<String>) -> Result<Reference, ReferenceError>
Reference::with_field(self, field: impl Into<String>) -> Result<Reference, ReferenceError>
Reference::instance(&self) -> &str;  Reference::item(&self) -> &str;  Reference::field(&self) -> Option<&str>
pub enum ReferenceError { NoScheme, NoInstance, NoItem, EmptyField, NotText }   // non_exhaustive; Error
```

The text is `secret:<instance>/<item>#<field>`; each part is percent-encoded (letters, digits and `-._~` stay), the
field may be left out and then names the item. `Display` and `FromStr` round-trip. An error never quotes the text.

## Faults (`guacara_api::error`)

```rust
pub fn unsupported(why: impl AsRef<str>) -> ProviderError
pub fn bad_value(why: impl AsRef<str>) -> ProviderError
pub fn internal(why: impl AsRef<str>) -> ProviderError
pub fn is_unsupported(error: &ProviderError) -> bool
```

A message names a field or a setting and never holds a value.

## Testing (`guacara_api::testing`, feature `testing`)

```rust
pub struct NoHost;                                  // Host: run answers unsupported; Debug, Clone, Copy, Default
pub struct Setup { pub password: Option<String>, pub lendable: Option<String> }   // non_exhaustive
Setup::new();  Setup::with_password(self, impl Into<String>);  Setup::with_lendable(self, impl Into<String>)
```

`Setup` says what the provider under test is: `password` unlocks a provider that starts locked; `lendable` names an
item that offers actions (needed when `describe` says `can_act`).

`testing::suite` has one function per rule, each `fn(&dyn SecretProvider, ...)` that panics when broken, and
`run_all(provider: &dyn SecretProvider, setup: &Setup)`:

| Function | Asserts |
| --- | --- |
| `describe_is_stable(p)` | the same description every call, with a title |
| `an_unknown_item_reads_as_missing(p, setup)` | `Missing`, never an error, with no fields |
| `a_locked_provider_answers_locked(p, setup)` | when `can_lock`: `lock`, then `Locked` from read, list and write, a wrong secret is a bad value, unlock opens it |
| `a_write_then_a_read_returns_the_fields(p, setup)` | when `can_write`: fields come back in the order asked; an unknown field is `Missing`; unnamed fields stay |
| `a_stale_revision_conflicts_and_leaves_the_value(p, setup)` | when `can_write` and revisions are kept: `Conflict` for write and remove |
| `removing_what_is_not_there_answers_missing(p, setup)` | when `can_write` |
| `a_listing_never_holds_a_value_and_pages(p, setup)` | when `can_list`: pages through `next` hold each item once within the limit; a query keeps what holds it |
| `an_action_in_a_listing_runs_and_changes_the_status(p, setup)` | when `can_act`: the first listed action runs, the status changes, the action then offered restores it |
| `a_slot_the_provider_does_not_offer_answers_unsupported(p, setup)` | every slot a `can_*` flag denies answers unsupported |
| `open(p, setup)` | unlocks a locked provider; the helper each function starts with |

Each function leaves the provider unlocked and holding nothing it made (ids begin `guacara-suite/`). The suite
names the caller `guacara-suite`.

## Gotchas

- Models are `#[non_exhaustive]`: outside this crate build them with `new`, `of`, `not` or `Default` and assign
  fields; a struct literal does not compile.
- Renaming a model type in this crate changes a kind's hash, as does any spelling change of a signature.
- A host passes a `&dyn Host` to every call; a provider that needs a program starts it through `Host::run`.
