# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- The app asks twice for the password a new vault is made with.
- What a form of a vault still needs is said under each field when it is sent, where the button was only off.
- `Settings::write_file` and `change_file` make a new file its owner's alone (`0600`) where files have modes; one that is there
  keeps its mode.
- The app asks before it removes a machine, a vault or an item with the keys on keeping it, and the button that removes takes no press
  for half a second, so a double click removes nothing. Escape clears the search, and a machine's id, the certificate it shows and the
  address agents ask at have a button that copies them.
- A name another machine, program or page gives is shown without blank letters and other characters that draw nothing, in the app and
  in the command's questions.
- Paired machines frame their messages as `cabuya` does (a big-endian length), so both ends of a pairing need a build from this
  change on. `guacara_link::serve` and `pair_answer` take a `guacara_link::Listener`, and `Link::dial`, `Dialer::to` and `pair_join`
  a `Route`.
- `guacara_link::pair_answer` and `pair_join` take no `work` directory: a pairing keeps the other's public key in memory.
- A machine that listens on `webtransport://` with no certificate of its own keeps the one it makes, in `webtransport.pem` beside the
  identity, so its hash outlives a restart. It is replaced every few days, and who pins it then needs the new one.
- `Settings::write_file` changes a TOML file in place: only what differs is written, and a person's comments, order and spelling
  stay, in what the app saves too. It takes a lock, `.guacara.cfg.lock` beside the file, so two programs that write it wait for each
  other. `replace_file` and `is_toml` are gone.

### Added

- A vault kept encrypted in memory and gone when the program ends: the provider `temporary`, in the command and the app. Given a
  password, it can be locked.
- A Bitwarden vault asks for the two-step code once, and then only when the server wants a new one, in the command, the app and the
  browser extension. `remember_two_step = false` asks at every sign-in.
- A provider may have its host keep a small piece for it across restarts: `Host::keep`, `Builder::keeps`.
- What a paired machine or a program may do can be set for one folder or collection of a vault, in the app (Single folders) and with
  `place` in a rule of the settings file: that folder alone, or everything but that folder.
- Two programs can pair over a connection they made themselves, such as one a gateway passes on (`pair_answer_over`,
  `pair_join_over`).
- An item can be held: to renew it, by one program at a time, whose hold a write then has to name, or to use it, by as many at once as
  its field `uses_at_once` says. `Guacara::hold`, over paired machines too, in the memory, file and system vaults.
- `Guacara::watch` waits until an item changes and tells which, without its value.
- The system vault opens with its password on Linux with GNOME Keyring, with nobody at the screen.
- The app says when a vault has no key for an item, and who can open it, and marks what another program keeps, which cannot be edited
  here.
- The system vault lists, reads and removes what other programs keep in the system's store when its setting `others` is on.
- A vault can say that an item is kept under a key it does not hold, and who can open it: `Outcome::Sealed` and
  `ItemInfo::sealed_for`.
- A file vault with a `key` in its settings and `create` is made by the first write, with no password typed.
- A vault may take a way to the network of its own: a proxy that is named, a script that chooses one, or none. `routes` in the
  configuration keeps them, `route` of an instance names one, and the app has them in Settings, Network. A proxy's password is a
  reference to where it is kept. A way that does not work is not gone around.
- The browser extension keeps vaults itself, with no server and no app: each is an encrypted file in the browser's storage, the same as the
  app's. Its settings save a copy of one, and take one in.
- `Host::file`: a provider with no files where it runs has its host keep them (`Filing`, `Filed`); `FileStore::at_the_host` is a vault
  over it. `guacara_sealed` makes and opens a file in a `Place`, a path or a `Kept` of the caller's; `path()` is now `place()`.
- The browser extension uses the vaults of other machines' Guácaras, with no app on the computer: it pairs by the PIN such a machine
  shows and connects over `ws://` or `wss://`. `serve.browser_origins` says which browsers may connect; absent, this extension in Chrome,
  Edge and Chromium.
- Up to eight apps of one user, each with its own configuration, take browsers at the same time. The browser extension shows which run, is
  paired with each by itself, and lists the logins of all together.
- `Host::carry`: a provider built for a browser has its host take messages to a paired machine (`Carry`, `Carried`).
- The browser extension opens vaults of its own, with no app on the computer: a vault on a server is set up in its settings, unlocked
  in its popup and filled from, by the same library and provider built for the browser. It needs Chrome 137 or Firefox 153, and asks
  the browser for each server by name.
- A setting that is a path has a button that chooses the file or the folder. A provider says which by `format`: `file-path`,
  `new-file-path` or `folder-path`.
- A server that knows its clients by an id (Bitwarden) sees one device: the app and the command make a UUID once, keep it in
  `guacara.installation` beside the configuration, and use it where `device_id` is left out. `Builder::installation` (feature
  `installation`) for other programs, and `SettingUse::InstallationId` for providers.
- `guacara act` and `guacara cache unlock` ask twice for a password that is made there. A provider says which by `format =
  "new-password"` in an action's form.
- `guacara::fetch_through`: a provider's HTTP exchange through the `ureq` agent of the program that uses the library.
- `cache.file.ask` (off by default): a person is asked for the password of the cache's offline copy when a read first needs it, so the
  command can use a copy that only a password opens.
- `Settings::change_file`: the settings in a file read, changed and written with nobody else writing it between.
- `guacara_link::Identity::kept_in`: an identity in the records of the program that uses the library, by `coqui_peer::storage`.
- Paired machines reach each other over a WebSocket (`ws://`, `wss://`), WebTransport (`webtransport://`) and a serial line
  (`serial://`) as well as TCP, wherever an address is given: `serve.listen`, `peers.<name>.address`, `guacara peers pair` and the
  `remote` provider. `serve.certificate` and `serve.certificate_key` name the listener's certificate; `certificate` of a machine or of a
  `remote` instance is the hash to expect there. The keys of both machines are proven inside the link as before.
- `guacara::serve` (feature `serve`): a program that uses the library shares its own vaults with programs of this computer, paired
  machines and SSH clients, from its own settings (`Keeper`), and asks its person (`Questions`). It is what the app did itself.
- A machine or a program can be let into one vault of another machine and not its others: an entry `desk/lab/`, chosen in the app
  beside the whole and the single items.
- `Guacara::ways` tells which vaults are one, reached in more than one way: a file named by two instances, or a vault of this
  computer that another machine shares too. The app shows what such a vault holds once, and its quick search finds each item once.
- What was refused whatever the settings said can be chosen, with the same defaults: a rule may allow `session.use`, for items of kind
  `session`, `item.place`, `item.options` and `item.lease`; `signs_sha1` of an instance lets its RSA keys sign with SHA-1;
  `serve.most_links` (32) and `serve.most_links_of_one` (4) say how many links there may be; `runs_programs` of a
  program with a key (`guacara clients add --runs-programs`) lets an agent over HTTP run what `agents` allows; `passes_on_keys`
  lets the keys of another machine sign for those this one serves; `serve.most_through` says how many machines a request may
  have come through (3). The app has a switch or a field for each.
- `guacara serve --http 127.0.0.1:7723` (`serve.http`) answers scripts over HTTP, each with a key that `guacara clients add` makes:
  it lists, reads and writes within the same grants, rules and questions as a paired machine. An agent finds the tools for its key at
  `/mcp` there. Off by default. Any address can be given (HTTP is not encrypted, and the command says so on one that others reach);
  web pages and other host names are answered once `serve.http_origins` and `serve.http_hosts` name them. `guacara::rest` (feature
  `rest`) for other programs. In the app it is the settings page **Scripts** (`serve.http_in_app`), where keys are made and removed.
- `guacara serve --announce` (`serve.announce`) tells the local network that this machine shares vaults, and `guacara peers near` lists
  those that do. Off by default: a name, an address and a port, no vault and no id. `guacara::near` (feature `near`) for other programs.
- `passes_on` for an instance over another machine or program (`remote`): machines paired with this one and programs let in here
  reach it through this one, within what both grant. Off by default. Who asked first is told along the way (`Caller::through`), named in
  the question and the record, and a request does not go round. A rule that denies `desk/personal` denies what is in it.
- `rules` for a paired machine and a program (`guacara::Rule`): exceptions that allow or deny levels and single acts on one
  instance or one item, so a machine may read every instance but one. `guacara peers list` shows them. In the app, the
  page of a machine or a program keeps whole vaults and single items from it (`kept_from`) and shows the finer rules of
  the file, which a save leaves as they are.
- `guacara-api`: the Guatiao kind `guacara_secrets` (`SecretProvider`: `describe`, `read`, `state`, `unlock`, `lock`,
  `list`, `look`, `write`, `remove`, `act`; `state` and `lock` take a `Stating` and a `Locking` naming the caller) and
  the object kind `guacara_host` (`Host::run`), with the models that cross them. Missing, locked, unavailable,
  unreachable, waiting, refused, conflicting and ambiguous are an `Outcome` in the answer, never a fault; a word an
  older build does not know reads as `Outcome::Unknown`, which is not done, and a lock state it does not know reads
  as `LockState::Unknown`, which does not answer now (`LockState::is_unlocked`).
  No answer defaults how it ended: one without its `outcome` (a `Lock` without its `state`) fails to decode. A field
  is secret unless it says `public`. Every value is a `Secret<String>`, a slot that carries one answers a `Value` in
  wiped memory (`Answer`), and no model prints a value. `Reference` parses and prints
  `secret:<instance>/<item>#<field>`.
- `guacara-api`: leases (a check out answers one, a `Secret<String>`, with `lease_ends_in`; reads and check ins name
  it; checking in one already gone is done), writes that name no item, `create_only`, `drop` and `expect`, `hosts`
  that are left (absent), replaced (a list) or cleared (an empty list), reads of the main field (never a seed or a
  private key) and `unless_revision`, listing by exact host, actions of the provider itself, a second step for
  `unlock`, and `Caller::on_behalf` and `deadline_ms`. Every model whose fields allow it is `Clone`.
- `guacara-api`: what `needs_person` means (nothing the host could give would do; only a person can: a locked provider
  that takes a secret does not set it), how `unlock` behaves for an attended and an unattended caller (a provider
  never waits for a person inside a call), and the environment of `Host::run` (the host chooses the base; a provider
  relies only on what it names in `env` and names in `remove_env` what must not be there), each said once.
- `guacara-api` feature `testing`: `NoHost`, `NoisyHost`, `Setup` and `suite`, the contract every provider passes:
  capability flags agree with unsupported slots, revisions are never a digest of a value, two writers at once leave
  one done and one conflict, the main field is never a seed or a key, an encoded field comes back as written, leases
  are exclusive or not as `Setup::exclusive_leases` says, and no answer quotes a program's output.
  `Setup::with_host` lends the provider a host of its own (a stand-in for the program it runs) on every call but the
  noisy-host check, and `Setup::with_unlock_without_secret` says a provider is opened by the system's own window:
  unattended `unlock` answers `locked` with `needs_person`, attended it answers `waiting` or done at once.
- `guacara-api`: `include/guacara.kinds.json`, the description other languages' kinds are generated from, and
  `include/guacara.schemas.json`, each model's schema by name for script SDKs; the kinds' tables, the models'
  required keys and both documents are pinned by a test.
- `guacara-api`: each kind is one generation until a release. A new slot is appended with a default body and a model grows
  by fields that default; the contract test pins each kind's hash, and a provider built before a slot changed is refused at load.
- `guacara-api`: `Host::fetch` of `guacara_host`, one HTTP exchange made by the host (`Fetch`,
  `Fetched`, `Header`; header values and bodies are secrets). `https` only unless the provider's settings allow `http`
  for that server and the host agrees; the host applies its proxy and certificates and follows no redirect to another
  origin; a server that cannot be reached, the time limit and the size limit are faults of their own
  (`error::unreachable`, `timed_out`, `too_large`). A host without a network answers unsupported.
  `NoisyHost::fetch` answers a server error made of `PROGRAM_SECRET`.
- `guacara-api`: `SecretProvider::sign` (`Signing`, `Signed`), for a provider whose private keys cannot be read out; it
  answers unsupported from any other.
  `ProviderInfo::can_sign` says it, `ProviderInfo::relays` says that what a provider answers is another machine's, and
  the suite holds a signing provider to a public `public_key` field and to refusing SHA-1.
- `guacara` feature `sign`: `Guacara::sign` signs with the private key an item of kind `key` holds (Ed25519, ECDSA,
  RSA with SHA-256 or SHA-512; never SHA-1), read past the cache for one signature and wiped, and
  `Guacara::public_keys` lists the public halves without reading each private key every time. The providers `memory`,
  `file` and `system` keep a field called `private_key` as kind `key`, so no read that names no field answers it.
- `guacara` feature `ssh-agent`: an SSH agent over the keys the instances hold (`guacara::ssh_agent`, `guacara ssh-agent`),
  on a Unix socket or a Windows named pipe only this user opens. It lists keys and signs and refuses every other
  request; the section `ssh_agent` of the settings names the keys it offers (none by default) and the ones a person
  is asked about at every use. The default log filter of the command records each request it serves.
- `guacara`: `Guacara` is `Clone`: a clone is another handle on the same instances, locks and cache, with an asker of its
  own (`Guacara::with_asker`) or opening nothing (`Guacara::without_unlocking`), so a request served on another thread
  can wait for a person while the first handle is used. `ssh_agent.in_app` and `serve.in_app` say whether the desktop
  app serves them.
- Desktop app, Settings: **SSH keys** (the app as an SSH agent, for the keys chosen), **Other machines** (pairing by a PIN, and
  for each machine the keys it may sign in with and the secrets it may read) and **Agents** (what an agent may read,
  where it may write, whether it may set a login's sites, which programs it may run and with which variables, and the
  command to register). "Add a vault" offers another Guácara on a paired machine.
- Guácara's own mark, a cave with a light in its mouth: the app's icon on Windows, macOS and Linux, the extension's icons,
  the unlock and first pages and Settings, About. `app/tool/brand.py` writes every file from the drawings in `app/brand/`.
- Desktop app: a question that comes by itself takes no key or press in its first moments, shows its warnings above
  everything an item holds, and where there is a warning refusing is the prominent button. Titles, hosts and names in it
  are one line each.
- `guacara-app`: the app runs the SSH agent and lets paired machines in while it is open, each off until it is turned on.
  Requests that need the person wait in a queue without holding up the library; machines are paired by a PIN shown here or
  typed here; what each may use, and what agents may do, is read and written as grants of a vault or an item.
- `guacara-link`: a proven, sealed link between two machines paired by a PIN, carrying `ssh-agent/1` and
  `guacara-secrets/1`.
- `guacara` features `peers` and `remote`, and the commands `guacara serve`, `guacara peers list|pair|remove` and
  `guacara ssh-agent --from <peer>`: a paired machine signs with the keys and reads the secrets `[peers.<name>]` grants
  it, nothing by default, with a person asked at every use unless `confirm` is off. Each request is decided from the
  proven key and the file as it is then, and recorded; nothing of a third machine, no session and no item whose vault does not say its kind is served.
- `guacara-secrets-remote`, with its plugin library: the provider `remote`, over what a paired machine lets this one read.
- `guacara-secrets-remote` also reaches what a program shares on this computer, with no address and no id: at the place that
  `GUACARA_SOCK` names (`pipe://NAME`, `pipe:///PATH`), else this user's usual one, or at one its `address` names. The system says
  that what listens there is this user's. So a program that links the library uses the vaults open in the desktop app without
  reading the app's configuration. `guacara-link`: `door::shared`, `Dialer::at_door`, `Link::peer`, `Identity::program_path`, and
  `Link::knock` without an id.
- `guacara-api`: places, where an item sits inside a vault. `Place` is a list of segments from the top (a folder
  path, an organisation and its collection), matched whole and exactly and never joined and split by the kind;
  `Place::parse` and `Display` write one for people (`/` between segments, `\/` inside one). `ItemInfo::places` (none
  is the top, the first the main one, several for an item in several), `Listing::under` and `deep`,
  `Writing::places` (absent leaves, empty moves to the top) and `ProviderInfo::can_place` and `can_write_places`.
  `SecretProvider::places` (`Placing`, `Placed`, `PlaceInfo`: each place's
  kind, whether it is writable and how many items sit directly in it) answers unsupported from a provider
  that keeps none, and the suite holds
  a provider that keeps places to listing by place, `deep`, moves, an item in two places, segments holding `/`, and
  `places` naming every place above an item. A reference still names an item by its id.
- `guacara-api`: `SecretProvider::vaults` (`Vaulting`, `Vaulted`, `VaultInfo`): the
  vaults a provider reaches, whether each can be read, what the caller may do there (`read`, `use`, `add`, `change`, `remove`),
  and an `id` and `revision` by which two ways to one vault are shown as one. `ProviderInfo::can_tell_vaults` says it answers.
- Each built-in provider tells its vaults. A sealed file holds a random id, kept as it is moved, renamed or given another
  password, and a random mark renewed at every save, so two copies show as one vault until either is changed; a file gets both
  the first time it is saved. `Guacara::vaults` asks an instance, and a paired machine asks with `Link::vaults` (`Asking::vaults`):
  it is told of the vaults it may use, with what it may do there, never of a third machine's.
- `guacara`, the Bitwarden provider and `guacara-browser`'s `desk`, `site`, `login` and `message` build for `wasm32-unknown-unknown`: with
  no programs, no libraries from files and a page's clock. `guacara_browser::Desk` answers a browser's request from any `Vaults`.
- `Builder::reads_settings`: a program that keeps its vaults' settings in its own configuration says what its own references
  (`file:…`) stand for in a sensitive one.
- `guacara`: `Builder::lends` looks for providers in a registry the program goes on using itself, after the library's own.
- The browser extension (`clients/browser`, Chrome, Edge and Firefox): it lists the logins of
  the site in front and fills one after a click, from the running app. It has no vault, no permission for any site and
  no dependency, fills only fields that can be seen, in the page or a frame of its own origin, and never submits.
- The desktop app: **Settings, Browser extension** turns the link on, lists the paired browsers and removes them; a dialog
  asks about a pairing, showing the code, and about a login for a page it is not plainly saved for.
- The desktop app begins a new vault as a file, and a release build no longer offers Memory, which forgets everything when
  the app closes, unless the configuration already has a memory vault.
- `guacara-browser`: the link between a browser's extension and the running desktop app, over cabuya on a pipe or socket
  only this user can open. A browser is paired once, by a code both sides show and the person accepts in the app; the app
  keeps its public id only. A paired browser may ask whether a vault is open, which logins match a site (never a
  secret), and for one of them to fill, and each request is decided on its own. An exact host over `https` is filled; another
  host of the same registered domain, another port and a plain `http` page need the person's yes in the app. The relay
  between the browser's own JSON framing and the link, and its registration, are here too.
- `guacara-app`: `browsers`, `serve_browsers`, `answer_browser` and `forget_browser`: the browser link served beside the
  app's calls, off until it is turned on, with the question that waits for the person as data.
- `guacara native install|uninstall|status` registers the command with this user's Chrome, Chromium, Edge and Firefox,
  and `guacara native-host` is what the browser then starts for the extension.
- A login typed into a page can be saved from the browser. The extension shows **Save this login** when a password is
  typed, and reads it only at that press. The desktop app always asks: a new login in a writable open vault, or the new
  password into the login of the same site and user name. No vault is unlocked for it. `guacara-browser`: the request
  `save`, `Subject::Save`, `Asking::answer_save`, `Vaults::writable` and `Vaults::write`. `guacara-app`:
  `answer_browser_save`, `Asked::Save` and `BrowserQuestion`'s `username`, `vaults`, `updates` and `default_choice`.
  A login saved for `host:80` is of that port alone.
- Places in the providers: `memory` keeps an item's places (seeded as paths people write) and `file` keeps them in
  its payload, a defaulted field so a file written before reads its items at the top; both list by place and answer
  the folders their items make, writable, with counts (an empty folder is not kept: no action makes one).
  `bitwarden` reads the account's folders, its organisations and the collections it can see from sync, nesting names
  with Bitwarden's `/`; an organisation's item sits in each of its collections, or in the organisation itself when it
  is in none the account can see. Its places are read-only. `system` keeps none: every item sits at the top.
- `guacara`: `Guacara::places` (opened as any other call when locked, never cached); the command line's `places
  <instance> [--under] [--deep]` (an indented tree, or each place in JSON), `list --under <place> [--deep]`, `set
  --place` (repeatable) and `--no-place`, and items' places in `look` and `list`; the tool server's `list_places`,
  `under` and `deep` on `list_items`, and `places` on `add_item` and `update_item`.
- `guacara-app`: `places` (a vault's places, each with its item count), `under` and `deep` on a listing, `places` on
  a write and on each item, and `can_place` and `can_write_places` on an instance's row. `app/`: a vault's folders as
  a tree under it in place of its kinds, the items directly in the folder chosen or everything beneath it, the folders
  an item sits in as links over its fields, and a Folder field in the item editor where the vault writes places (one
  of its folders, or a new one typed). The provider's own word for a place (organisation, collection) is the icon's
  tooltip.
- `guacara-app` links the `file` provider, so the desktop app offers Memory, Bitwarden, the system's store and a file.
  `app/`: a file vault not made yet shows its `set_up` form, a password and Create, in place of the unlock form.
- `guacara-app`: `instance_settings` answers a reference held in a sensitive setting as it is (only a secret held as a
  value is replaced by the placeholder). `app/`: such a setting is drawn as text, never dots, with a picker of the open
  vaults, their items and a field that writes `secret:<vault>/<item>#<field>` and reads no value.
- `guacara-app`: a secret written in the configuration file itself is not put back when a setting that decides who
  receives it changes (`#[schema(destination)]`): the form is told which to type again, and why. A reference is shown in
  the form and stays as it is. The Bitwarden provider marks its addresses and `allow_http`.
- `guacara` feature `http`: `ProcessHost::fetch` through `ureq` and `coqui-syshttp` (the system's proxy and the
  operating system's certificate verifier), redirects followed only within the origin, with no async runtime.
- `guacara-secrets-memory` and its plugin library: a provider that keeps items in the instance, with a password that
  locks it and `set_password` to change it, paging, revisions, and `check_out` and `check_in` with leases on
  lendable items, exclusive or, with `exclusive_leases` off, many at once.
- `guacara`: the library a host links. `Settings` (described by Guatiao, unknown keys refused) name instances by
  provider and provider settings, checked against the provider's schema before it is built; a setting the provider
  marks sensitive may be a reference read through another instance, and a circle of instances is refused with an
  error naming them. `Guacara::builder()` takes the caller's registry, the settings, a `Host` (by default one that
  runs programs through `coqui_transport::process`) and an `Asker`. `resolve`, `read`, `list`, `look`, `write`,
  `remove`, `act`, `state`, `unlock`, `lock`, `instances` and `providers` all block and take the caller; a missing
  field of a done answer is an error naming the instance, item and field, never an empty value.
- `guacara`: a locked instance is unlocked by the secret of another (`unlock_with`), by the host's `Asker` for an
  attended caller, or by calling `unlock` once for a system that shows its own window; otherwise it answers `Locked`
  with `needs_person` and returns at once. The library never prompts. `ProcessHost` starts programs from the calling
  process's environment and ends every process a program started when its time or output limit is passed (a job
  object on Windows, a process group on Unix); a service supplies its own host.
- `guacara`: a cache in memory, off unless turned on: wiped entries keyed by instance, item and field, dropped at the
  sooner of the provider's end and the configured ceiling, asked again at `ask_again_in` (an unreachable provider is
  answered from the entry only when the settings allow it), replaced by a new revision, emptied by `lock`, and never
  holding a read made under a lease.
- `guacara` feature `config-file` (TOML or JSON through anycfg).
- `guacara` command: `providers`, `instances`, `state`, `list`, `look`, `get`, `set`, `remove`, `act`, `unlock` and
  `lock`; `--config` (`GUACARA_CONFIG`), `--format text|json`, `--who`, `--no-prompt`; a secret comes from standard
  input or a prompt that does not echo, never an argument, and a value is printed only by `get --show`. Exit
  statuses: 0 done, 1 failed, 2 wrong invocation, 3 locked, 4 missing, 5 waiting or needs input, 6 refused,
  7 unavailable or unreachable, 130 interrupted.
- `guacara-secrets-system` and its plugin library: a provider over the system's own credential store (Windows
  Credential Manager, the macOS Keychain, the Linux Secret Service through `keyring-core`), with the id `system` and a
  `service` setting that names the entries it keeps. An item is one encoded record, so its fields, kinds, hosts and
  title survive; a record over what Credential Manager holds is cut into chunks, written before the head that names
  them, so a write that stops half way leaves the old value. Revisions are a counter of the service, which goes with its last item (so an emptied service leaves nothing in the
  store and counts again from 1), and a check and its write hold a lock file shared between processes. A locked store answers `locked` with `needs_person`. It never
  opens the real store in a test process or when `GUACARA_NO_REAL_STORE=1` is set (every call answers `unavailable`).
  `unlock` asks the system to open its store: unattended it answers `locked` with `needs_person`, attended it asks for
  the system's own window and answers `waiting` once the system has the request (`lock` is unsupported, `can_lock` is
  true). Credential Manager is never locked. On the Secret Service the default collection's lock is read before each call, a missing
  service answers `unavailable` at once (kept for ten seconds) and a call is time-limited; the Keychain has no read of
  its lock that cannot prompt, so its prompt appears when the store is next used; a locked keychain that has no window
  to ask in answers `locked`. Run on Windows, on Linux (GNOME Keyring: no service, no keyring, unlocked, locked) and on
  macOS 15 (a throwaway keychain, and a locked login keychain over a remote shell).
- `guacara-sealed`: an encrypted file like LUKS, with nothing of Guácara in it. One random master key encrypts the
  payload (XChaCha20-Poly1305, a fresh HKDF-SHA256 payload key and a fresh 192-bit nonce on every write) and each key
  slot wraps it under a password (Argon2id, 64 MiB, 3 passes, 1 lane) or a 32-byte key (HKDF-SHA256). A header code
  under a key derived from the master key covers the slot table and the payload's salt, so a slot added, removed,
  altered or spliced in is found once a slot opens; Argon2id costs under a floor or over a ceiling and lengths past
  their bounds are refused before anything is derived or allocated. Adding, changing and removing a slot rewrite only
  the header; `rekey` draws a new master key. Writes are whole (a temporary file renamed over the file), one at a time
  through a lock file, and answer `Changed` when the file on disk is not the one last read or written here (a
  different counter or a different header code, so two copies that reached one counter are told apart) and
  `RolledBack` when a valid file with a lower counter than the one verified here was put back (the first open cannot
  know). The lock is waited for within a time limit (`DEFAULT_LOCK_TIMEOUT`, 5 seconds; `set_lock_timeout`,
  `create_within`) and then answers `Busy`. A header whose password slots together cost more than `MAX_UNLOCK_WORK`
  (memory times passes, summed) is refused before anything is derived, and `Locked::unlock_password_slot` tries one
  slot by its id. A symbolic link at the path is followed: its target is replaced and the link stays. Unlocking hands
  the payload it opened to the first read, which does not decrypt it again. The master key and the opened payload are
  wiped when dropped. The format is documented field by field and pinned by a known-answer test.
- `guacara-secrets-file` and its plugin library: a provider with the id `file` that keeps its items in a sealed file,
  as one Guatiao value in its wire encoding. It lists, looks at, reads, writes with revisions from one counter and
  removes; every call reads the file again, and a write that meets another writer's change reads again and retries,
  so two instances on one file lose no update. It starts locked and opens with a password, or by itself with a
  32-byte `key` (base64, usually a reference) until it is locked by hand. Its own actions are `set_up` (make the
  file, offered when `create` is set), `add_password`, `change_password` and `remove_password` (never the last).
  Settings: `path`, `create`, `locks_after_secs`, `key`. A write waits for another writer's lock for the caller's
  `deadline_ms`, else 5 seconds, and then is a fault; an older copy of the file put in its place while it is open is
  a fault that says so, until the instance is locked and unlocked again.
- `guacara`'s cache keeps an offline copy in a sealed file (`cache.file = { path, key }`, feature `cache-file`): while
  it is open every change to the entries is written to it, and opening it loads them, so they outlive the
  process. It opens by `Guacara::cache_unlock` with a password, or by the key `cache.file.key` names (also by
  itself on first use); `cache_state` says off, locked or open, `cache_lock` wipes memory and closes it, and
  `cache_clear` forgets every entry. A lease read never lands in it and an entry never answers past its end; an
  entry loaded from it answers when its provider is unreachable and `serve_when_unreachable` allows it, or
  while fresh with `serve_fresh_from_file`. An older copy of the file put in its place while it is open drops what
  the file had given the cache, closes it and logs a warning; the cache goes on from memory. A write that cannot take
  the file's lock in 5 seconds is skipped and logged. `cache.file_allowed = false` refuses it. New error
  `Error::Cache`.
- `guacara cache state|unlock|lock|clear` on the command line; the password comes from standard input or a
  prompt that does not echo.
- `guacara-secrets-bitwarden` and its plugin library: a provider over a Bitwarden or Vaultwarden vault, with the id
  `bitwarden`, that speaks the server's API itself through the host's `fetch` and decrypts on this host; no Bitwarden
  program is needed. It logs in with the master password (two-step login by authenticator, YubiKey OTP or e-mail code
  and the new-device check, answered through `unlock` as `needs_input`) or a personal API key, renews its access token,
  and unlocks by deriving the master key (PBKDF2-SHA256 or Argon2id) and opening the account's key, so a wrong
  password is refused on this host. It lists, looks at and reads personal items, organisations' items (RSA-OAEP) and
  items with a key of their own (`username`, `password`, the current `totp` code with the seconds it lasts,
  `totp_seed`, `uri`, `notes`, custom fields), decrypting only what a call needs and checking every value's MAC first.
  Keys stay in memory; the encrypted vault is kept for `ttl_secs`. Nothing the server says is quoted. It offers no
  write. Settings: `server`, `identity_url`, `api_url`, `allow_http`, `email`, `password`, `client_id`,
  `client_secret`, `device_id`, `timeout_secs`, `ttl_secs`. Tested against a stand-in server whose vault is encrypted
  in the test, and against published vectors; a test against a real server is ignored unless asked.
- `guacara-secrets-bitwarden`: the live test (`tests/live.rs`, ignored unless asked) registers its own throwaway
  accounts on a server that takes sign-ups, makes their items, an organisation and two-step login, runs every slot
  against them through the library's default host and deletes them. It passed against Vaultwarden 1.38.0 on Windows
  and Linux: password and API-key logins, PBKDF2 and Argon2id, every field, organisations' items, items with their own
  key, one-time codes, renewal by refresh token, the second step of two-step login, and a new device (Vaultwarden asks
  no confirmation). Bitwarden's own server has not been run against.
- `guacara`: the feature `inject` and the command `guacara run`: a program is run with secrets handed to it (`--env
  NAME=<reference>`, `--stdin <reference>`, `--file NAME=<reference>`) and its output passes through with every value
  replaced by `****`, also when a value is split across reads. Every reference is resolved first and one that is not
  done ends the command with its status before the program starts. A file is private to its owner and removed when the
  program ends or is interrupted; `--timeout` ends the program and everything it started. No value is an argument.
- `guacara set` keeps more than one value: `--from-env NAME=VAR` (the command's own environment), `--from-file
  NAME=PATH`, `--generate NAME[=LENGTH]` with `--charset` (the system's random source, printed only with `--show`),
  `--public NAME=VALUE`, `--field NAME` for the value on standard input, and `--title`, `--kind`, `--host`, `--drop`
  beside the existing `--create-only` and `--expect`. `guacara copy <from> <to>` reads one secret and writes the
  other inside the process and prints no value. In the library (feature `inject`), `build_fields` makes the fields of
  a write from references, generated values, public text or values in hand, and `generate` makes a value.
- `guacara mcp` (feature `mcp`, on in `cli`): the tools of an agent host over the Model Context Protocol on standard
  input and output: `list_instances`, `state`, `list_items`, `look_item` (never a value), `add_item` and `update_item`
  (fields from references, generated values or public text), `use_secret` (a program run with secrets handed to it,
  masked bounded output) and `read_secret`. Every call is made as the caller `mcp` for the client the host named,
  unattended, with the call's `purpose`; a locked instance answers locked and needs a person. The settings `agents`
  (`accept_values`, `run`, `programs`, `variables`, `reveal`, `write`, `hosts`) decide what an agent may do and refuse everything by default; the
  checks are `AgentSettings::{check_value, check_run, check_reveal}` in the library, and `guacara::mcp::serve` serves
  any reader and writer, so a service can offer the same tools. The server is written here over Guatiao's JSON, as
  it is synchronous and needs no runtime.
- `guacara`: instances changed while the library runs: `Guacara::check_instance`, `set_instance` and
  `remove_instance`, with `settings_schema`, `instance_settings` and `describe` for a host that edits the
  configuration. A sensitive setting saved this way must be a reference to another instance; one written as a value
  is refused, naming the setting. `Settings::to_text` and `write_file` (feature `config-file`) write the
  configuration in TOML or JSON, replacing the file whole.
- `guacara-app`: the Guatiao kind `guacara_app`, what the desktop app asks of the library (the configuration, the
  providers with their settings schemas, the instances and their locks, `unlock`, `lock`, `list`, `look`, one value at
  a time with `read_field`, `write`, `remove`, `act`, a password generator, and saving and removing instances in the
  configuration file), served by `AppProvider` over one configuration file. Every call is made for the caller
  `guacara-app`, attended, with no `Asker`: a locked answer comes back as data. Tokens and leases stay in the provider.
  `describes/` holds the kind's description, its models' schemas and the forms it serves, pinned by a test.
- `guacara`: `Guacara::find` answers an item only by its stored id, letter for letter (`ItemInfo::has_id`), and every
  grant, confirmation and signature goes by it: a provider that finds an item by its title or another spelling opens
  nothing and skips no question. An entry of `ssh_agent.confirm` that is no stored id asks about every key of its
  instance, and `SshAgent::confirming_every_use` asks about every key.
- `guacara mcp`: once `agents.reveal` names anything, an agent may copy (a `reference` in `add_item` or `update_item`)
  only what it names, so no copy can be read where it was written, and an entry for one item counts only for the item
  stored under exactly that id.
- `guacara mcp`: `agents.write` (instances or items, none by default) names where an agent may use `add_item` and
  `update_item`, and `agents.hosts` (off by default) whether it may set an item's hosts, which decide the sites a login
  is filled in on.
- `guacara mcp`: with `agents.run = "allowlist"` the server finds the program itself, on its own `PATH` and never in the
  current directory, and starts that file; `agents.variables` (none by default) names the environment variables an
  agent may set for it. `AgentSettings::check_run` answers what to start.
- `guacara-api`: the module `question` (`plain`, `first_few`) makes text of an item, a provider or another program fit
  for a question: no control, format or line separator character, and a bounded length. Every question of the library
  and the browser link uses it. `guacara-browser`'s `Subject::Fill` and `guacara-app`'s `BrowserQuestion` name at most
  five hosts of a login and count the others in `more_hosts`.
- `guacara-link`: a connection that has proved no key has a seat of its own kind (`MAX_UNPROVEN`,
  `MAX_UNPROVEN_OF_A_SOURCE`, 5 seconds; for a newcomer the oldest of its address is ended, or the oldest of an address
  that holds the most) and takes none of the `MAX_LINKS` of proven peers. `pair_answer` shows another PIN after a wrong guess, `MAX_PINS` in all and one guess each, and says at the end
  that wrong PINs ended it; `Shown::wrong` counts them.
- `guacara ssh-agent` listens by default at `\\.\pipe\guacara-ssh-agent-<SID>` on Windows, so two users of one machine have
  one each. The line it prints names it.
- `guacara serve` and `guacara ssh-agent`: a question at the terminal is answered only by what is typed after it is shown,
  and one nobody answers is refused by itself after two minutes. A paired machine has one question waiting at a time
  (`Asked::Busy`); its other requests that need one are refused meanwhile, for every host's `Asker`. A question that
  follows another is shown once the keyboard was quiet for 0.7 seconds, so a late yes does not answer it.
- `guacara::ssh_agent`: while the instance a `confirm` entry names is locked or does not answer, every key is asked
  about, since another instance may offer the same one.
- `guacara::peers`: a look and a listing of a paired machine never ask for the password of a locked instance. The
  question about a read names the secret fields the item holds first (`fields_in_question`), and a read with too many
  names the item does not have is refused.
- The desktop app shows a key as asked about wherever the agent would ask, so saving the page keeps it, and says when a
  wrong PIN came while a machine is paired.
- `guacara-native`: the desktop app's one native file, a `cdylib` with the app's kind as a provider and the C surfaces
  of guatiao and its forms.
- `app/`: the desktop app on caney and guatiao, for Windows, macOS and Linux. The instances with their lock marks, the
  kinds under each and a search over titles and hosts; the items of the instance chosen, or its unlock form in their
  place (a password, a provider's next form, or the system's own window); the item with its hosts as links, its
  public fields, its secrets as dots with Reveal and Copy (one value read at that moment, hidden again after 30
  seconds or on leaving the item; a one-time code with the seconds it has left; a copy marked private for the
  clipboard history, and not cleared afterwards), its actions, Edit and Remove. Instances are added and changed
  through their provider's settings schema, and items with a password generator. The library runs in an isolate of
  its own. Light and dark; Ctrl+K, Ctrl+F, Ctrl+L, Ctrl+N and Enter. A form drawn from a provider's schema obscures
  every field under a mark of secret, also one set on a whole object, list or map.
- `guacara-providers`: the providers built into the command and the desktop app, one feature each (`file`, `system`,
  `bitwarden`, `remote`, `memory`). `guacara` depends on no provider and names none: `Builder::library` and
  `Builder::libraries` take the ones a host links, in the order they are offered, and the cache's offline copy has its own
  feature, `cache-file`.
- `guacara-cli`: the `guacara` command, a crate of its own; `guacara` has no feature `cli` and no program.
- `guacara-api`: `SettingUse`, what a provider says one of its settings is for (`x-guacara-use`): a paired machine's id and
  address, this machine's identity, items for a demonstration. The app kind answers it (`ProviderRow::machine`,
  `demonstration`) with `InstanceRow::relays`, and neither the kind nor the app compares a provider's id.
- `guacara-secrets-bitwarden`: the SSH keys of a vault, as `private_key` and a public `public_key`, so they serve the SSH
  agent.
- `guacara`: `Guacara::load_libraries` loads provider libraries into a running library. The desktop app's settings list the
  types of vault, say which library did not load, and add or remove one (`add_library`, `remove_library`,
  `Config::libraries`): its type can be chosen at once.
- `guacara-api`: `ItemInfo::username`, the user name an item signs in as when a public field holds it. Every provider says
  it, a `query` finds it, and `guacara list` and the app's list show it, so two logins of one site can be told apart. An
  agent and a paired machine are still given no value: their listings leave it out, and no query of theirs finds it. `Listing::admits` is the whole test of a listing (`query`, `host`, `under`), one for every provider.
- The desktop app brings the `guacara` command, in `bin/` beside it, on Windows and Linux. Its settings have the browsers
  start it (`browser_setup`, `set_up_browsers`), only when the person chooses so, and give its whole path for an agent
  (`Agents::command`).
- `guacara`: `Builder::waits_for_window`: a call that has the system show its unlocking window waits for the answer and then
  goes on. The command does so on a terminal, for at most two minutes, where it ended with `waiting` before.
- `guacara`: two programs on one cache file keep each other's entries: a write takes over what the other added, changed and
  forgot, where the last writer's entries were all the file kept.
- `guacara-api`: `kept` (`KeptItem`, `KeptField`, `check_write`, `write_conflict`, `remove_conflict`) and `Listed::page`, the
  rules of a provider that keeps items of its own, which the providers `memory`, `file` and `system` had each written out.
  What their stores hold is unchanged.
- `guacara-secrets-system`: on macOS a window of the Keychain that the person closes, or gives another password, answers
  `refused` at once; it came up four times before the call ended with `unreachable`.
- The desktop app clears a copied secret from the clipboard after 30 seconds, as a vault is locked and as the app is closed,
  only while it is what is there; and it locks the vaults while the person is away: as the screen locks, as the computer
  sleeps, and after 15 minutes without a touch or the time chosen in the settings.
- Other programs of the same user can use the vaults that are open in the desktop app, so a vault is unlocked once
  (`programs.<name>`, `serve.programs_in_app`, `serve.door`, `serve.programs_id`, `guacara::peers::Peers::programs`,
  `guacara_link::door`; for a program that asks, the feature `share` with `Builder::shares` and `Guacara::without_sharing`). The
  `guacara` command asks too, except where it serves others itself (`serve`, `ssh-agent`, `mcp`). It is off
  until it is turned on, the person is asked about each program once and says what it may do, and a page of the settings
  lists them. A question shows where the program runs from, and a program that was refused waits before it can ask again. What
  is turned off, forgotten or granted in the app holds at once, also when the file cannot be written. It does not protect against
  harmful software that runs as the same user.
- The desktop app has a quick search: a small window over the others that finds an item of an open vault by title, user name or host, and
  copies its password, user name or one-time code. It opens from the tray's menu, by a key that works in every program (none until
  the person chooses it) and by starting the app with `--search`. The app can start as the person signs in, with no window; off until turned on.
- The text the desktop app shows can be selected and copied, but for a pairing PIN.
- The desktop app lists a login at once when a browser saved it, and what a paired machine or a program changed; the open list stayed
  as it was. `Guacara::changes` counts what is written and removed, and `Browsers` and `Sharing` of `guacara-app` have `changes`.
- A press beside a form of the desktop app leaves it open; it closed it, and what was typed was lost.
- The browser extension says so when the browser gave it no key.
- On Windows the desktop app gives a notice when a browser asks while its window is behind another program's.
- The desktop app is built with Flutter 3.52.0-1.0.pre-447. On Linux under Wayland the app could stop answering while its window
  was drawn, a deadlock in Flutter that this version mends.
- In a release build of the desktop app every keyboard shortcut works, and the quick search takes a key chosen in the
  settings.
- A server whose certificate this computer does not trust is told as that, and why, no longer as one that could not be reached.
- Each setting of the providers that come with Guácara has a title in the desktop app's form, and is explained in plain words; the
  memory provider's had none.
- Saving a provider's settings never gives an entry of a list the secret of the one beside it: where the entries do not tell whose
  it is, the secret is to be typed again. It happened with a provider from a file whose list marks no field as an entry's name.
- A secret that is selected in the desktop app and copied by keys or by the menu is marked private and cleared after 30 seconds, as
  with the Copy button; it was copied as any text. This holds in a form drawn from a provider's settings as well.
- The desktop app has looks to choose from, each light and dark, apart from the choice of light, dark or the system's. A mode
  chosen before is kept.
- The desktop app for macOS brings the `guacara` command in its bundle, is in no sandbox, and raises its limit of open files.
- The desktop app goes on as its window is closed, with an icon in the tray (the menu bar on macOS) that opens it again, locks every
  vault and quits it, and shows whether a vault is open and whether a question waits. A browser that asks brings the window; a
  program or a machine marks the icon and gives a notice. One app runs for each configuration, and the window comes back where
  it was.
- The desktop app answers the next page of a listing to a paired machine, and after three questions in a row without a yes it
  refuses that machine unasked for a while (`guacara::peers::Memory`).
- What a paired machine may do is chosen as it is paired: none, read, modify or full, over every instance (`Access`,
  `peers.<name>.access`, `guacara peers pair --access`, and the app's dialog and page of the machine). A paired machine can
  now add, change and remove items where it is let (`Asking::write`, `Asking::remove`; the provider `remote` writes and
  removes), with a grant by name in `peers.<name>.write`. The person is asked about each change and removal, with its new
  name and the sites of a login, and a private key is read only with full access or where its item is granted by name.
- `guacara-sealed`: on Windows a vault's file is read and written while another program replaces it or has it open for a moment;
  it was answered as a file that could not be read. Two writers through a symbolic link always share one lock.
- `guacara` and `guacara-browser`: so are the configuration file and the list of paired browsers.
- The configuration file is `guacara/guacara.cfg` in the platform's configuration directory; it was `guacara.toml` beside that folder.
  A first line may name its format (`#!json`), and without one it is TOML. The app and `guacara peers` keep the format a file has.
  A relative path in it stays relative when they write the file.

### Fixed

- The app sees at once that a vault locked itself after its own time; it went on listing its items until something was read.
