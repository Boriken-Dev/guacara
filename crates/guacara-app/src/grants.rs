//! What the settings grant, between the lines of the file (`vault`, `vault/item`) and what the app draws.

use alloc::borrow::ToOwned;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use std::path::PathBuf;

use guacara::{
    Access, AgentSettings, PeerSettings, ProgramSettings, Rule, RunPolicy, ServeSettings, Settings,
    SshAgentSettings,
};

use guacara_api::Place;

use crate::model::{
    Agents, Beyond, FolderGrant, Grant, Machine, OfferedKey, Program, Running, Serving, SshKeys,
};

/// The vault and the item a line names.
fn split(entry: &str) -> (&str, Option<&str>) {
    match entry.split_once('/') {
        Some((vault, item)) => (vault, Some(item)),
        None => (entry, None),
    }
}

/// Whether `line` names something in what `entry` names, a vault another machine keeps: `desk/lab/`.
fn is_in(line: &str, entry: &str) -> bool {
    entry.ends_with('/') && line.starts_with(entry)
}

fn entry(vault: &str, item: Option<&str>) -> Result<String, String> {
    if vault.is_empty() || vault.contains('/') || item.is_some_and(str::is_empty) {
        return Err(format!("{vault:?} is no vault that can be named here"));
    }
    Ok(match item {
        Some(item) => format!("{vault}/{item}"),
        None => vault.to_owned(),
    })
}

fn grants(entries: &[String]) -> Vec<Grant> {
    entries
        .iter()
        .map(|entry| {
            let (vault, item) = split(entry);
            Grant {
                vault: vault.to_owned(),
                item: item.map(str::to_owned),
            }
        })
        .collect()
}

/// The lines `grants` are written as, each once.
pub(crate) fn entries(grants: &[Grant]) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for grant in grants {
        let line = entry(&grant.vault, grant.item.as_deref())?;
        if seen.insert(line.clone()) {
            entries.push(line);
        }
    }
    Ok(entries)
}

/// Whether a rule keeps everything of a vault or an item back and says nothing else, which is what the app draws and writes.
fn keeps_all(rule: &Rule) -> bool {
    rule.place.is_none()
        && rule.allow.is_empty()
        && matches!(rule.deny.as_slice(), [deny] if deny == "full")
}

/// The acts no level includes, which the app draws and writes each by its own switch.
const SESSIONS: &str = "session.use";
const PLACES: &str = "item.place";
const OPTIONS: &str = "item.options";
const LEASES: &str = "item.lease";

/// Whether a rule allows such acts and says nothing else.
fn goes_beyond(rule: &Rule) -> bool {
    let beyond = |act: &String| [SESSIONS, PLACES, OPTIONS, LEASES].contains(&act.as_str());
    rule.place.is_none()
        && rule.deny.is_empty()
        && !rule.allow.is_empty()
        && rule.allow.iter().all(beyond)
}

/// What a level of a folder is written as: what it allows, and what of the levels above it denies, so that the folder has that level
/// whatever the machine may do with the rest of the vault.
const fn level(access: Access) -> (&'static [&'static str], &'static [&'static str]) {
    match access {
        Access::None => (&[], &["full"]),
        Access::Read => (
            &["read"],
            &[
                "item.add",
                "item.change",
                "item.remove",
                "key.read",
                "key.use",
            ],
        ),
        Access::Modify => (&["modify"], &["item.remove", "key.read", "key.use"]),
        Access::Full => (&["full"], &[]),
    }
}

/// The folder a rule is about and the level it gives there, where it says that and nothing else.
fn folder(rule: &Rule) -> Option<FolderGrant> {
    let place = Place::parse(rule.place.as_deref()?);
    let access = [Access::None, Access::Read, Access::Modify, Access::Full]
        .into_iter()
        .find(|access| {
            let (allow, deny) = level(*access);
            rule.allow == allow && rule.deny == deny
        })?;
    (!rule.on.contains('/')).then(|| FolderGrant {
        vault: rule.on.clone(),
        folder: place.segments,
        access,
    })
}

fn of_folder(folder: &FolderGrant) -> Result<Rule, String> {
    let place = Place::new(folder.folder.iter().cloned());
    if place.is_top() {
        return Err("a folder has a name".to_owned());
    }
    let (allow, deny) = level(folder.access);
    let words = |acts: &[&str]| acts.iter().map(|act| (*act).to_owned()).collect();
    Ok(Rule {
        on: entry(&folder.vault, None)?,
        place: Some(place.to_string()),
        allow: words(allow),
        deny: words(deny),
    })
}

fn beyond(rules: &[Rule]) -> Vec<Beyond> {
    let mut all: Vec<Beyond> = Vec::new();
    for rule in rules.iter().filter(|rule| goes_beyond(rule)) {
        let (vault, item) = split(&rule.on);
        let held = all
            .iter()
            .position(|held| held.vault == vault && held.item.as_deref() == item);
        let at = held.unwrap_or_else(|| {
            all.push(Beyond {
                vault: vault.to_owned(),
                item: item.map(str::to_owned),
                ..Beyond::default()
            });
            all.len() - 1
        });
        let allows = |act: &str| rule.allow.iter().any(|allowed| allowed == act);
        all[at].sessions |= allows(SESSIONS);
        all[at].places |= allows(PLACES);
        all[at].options |= allows(OPTIONS);
        all[at].leases |= allows(LEASES);
    }
    all
}

/// The rule `beyond` is written as; none where it gives nothing.
fn ruled(beyond: &Beyond) -> Result<Option<Rule>, String> {
    let allow: Vec<String> = [
        (beyond.sessions, SESSIONS),
        (beyond.places, PLACES),
        (beyond.options, OPTIONS),
        (beyond.leases, LEASES),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, act)| (*act).to_owned())
    .collect();
    let on = entry(&beyond.vault, beyond.item.as_deref())?;
    Ok((!allow.is_empty()).then(|| Rule {
        on,
        place: None,
        allow,
        deny: Vec::new(),
    }))
}

fn kept_from(rules: &[Rule]) -> Vec<Grant> {
    let kept: Vec<String> = rules
        .iter()
        .filter(|rule| keeps_all(rule))
        .map(|rule| rule.on.clone())
        .collect();
    grants(&kept)
}

fn other_rules(rules: &[Rule]) -> Vec<String> {
    let said = |rule: &Rule| {
        let part = |may: &str, acts: &[String]| {
            (!acts.is_empty()).then(|| format!("{may} {}", acts.join(", ")))
        };
        let parts = [part("allow", &rule.allow), part("deny", &rule.deny)];
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        let on = match &rule.place {
            Some(place) => format!("{}, in {place}", rule.on),
            None => rule.on.clone(),
        };
        format!("{on}: {}", parts.join("; "))
    };
    rules
        .iter()
        .filter(|rule| !keeps_all(rule) && !goes_beyond(rule) && folder(rule).is_none())
        .map(said)
        .collect()
}

/// `held` with `kept_from` as the vaults and items kept back whole, `beyond` as what goes beyond the levels and `folders` as what holds
/// for single ones, each only where it is said; the finer rules stay.
pub(crate) fn rules(
    held: &[Rule],
    kept_from: Option<&[Grant]>,
    beyond: Option<&[Beyond]>,
    folders: Option<&[FolderGrant]>,
) -> Result<Vec<Rule>, String> {
    let replaced = |rule: &&Rule| {
        (kept_from.is_some() && keeps_all(rule))
            || (beyond.is_some() && goes_beyond(rule))
            || (folders.is_some() && folder(rule).is_some())
    };
    let mut rules: Vec<Rule> = held
        .iter()
        .filter(|rule| !replaced(rule))
        .cloned()
        .collect();
    let kept = entries(kept_from.unwrap_or_default())?;
    rules.extend(kept.into_iter().map(|on| Rule {
        on,
        place: None,
        allow: Vec::new(),
        deny: Vec::from(["full".to_owned()]),
    }));
    for beyond in beyond.unwrap_or_default() {
        rules.extend(ruled(beyond)?);
    }
    for folder in folders.unwrap_or_default() {
        rules.push(of_folder(folder)?);
    }
    Ok(rules)
}

/// The keys the agent offers. One is asked about when its own line or its vault's is in `confirm`, and wherever the agent
/// may ask because of a line there that names something else: what the page shows is what a save keeps, and a slip in
/// the file must not end the asking.
pub(crate) fn offered(settings: &SshAgentSettings, is_vault: impl Fn(&str) -> bool) -> SshKeys {
    let offers = |line: &str| settings.keys.iter().any(|key| key == line);
    let asked = |line: &str, vault: &str| {
        settings.confirm.iter().any(|entry| {
            let (of, item) = split(entry);
            entry == line
                || entry == vault
                || is_in(line, entry)
                || !is_vault(of)
                || (of == vault && item.is_some() && !offers(entry) && !offers(vault))
        })
    };
    SshKeys {
        keys: settings
            .keys
            .iter()
            .map(|line| {
                let (vault, item) = split(line);
                OfferedKey {
                    vault: vault.to_owned(),
                    item: item.map(str::to_owned),
                    ask: asked(line, vault),
                }
            })
            .collect(),
    }
}

pub(crate) fn offer(settings: &mut SshAgentSettings, wanted: &SshKeys) -> Result<(), String> {
    let mut keys: Vec<String> = Vec::new();
    let mut confirm = Vec::new();
    for key in &wanted.keys {
        let line = entry(&key.vault, key.item.as_deref())?;
        if keys.contains(&line) {
            continue;
        }
        if key.ask {
            confirm.push(line.clone());
        }
        keys.push(line);
    }
    // A key that is asked about while the rest of its vault is not has no line of its own on the page: it stays asked.
    let hidden = settings.confirm.iter().filter(|line| {
        let (vault, item) = split(line);
        item.is_some()
            && !settings.keys.contains(line)
            && !keys.contains(line)
            && keys.iter().any(|key| key == vault || is_in(line, key))
    });
    confirm.extend(hidden.cloned());
    settings.keys = keys;
    settings.confirm = confirm;
    Ok(())
}

pub(crate) fn machine(name: &str, peer: &PeerSettings) -> Machine {
    Machine {
        name: name.to_owned(),
        id: peer.id.clone(),
        address: peer.address.clone(),
        certificate: peer.certificate.clone(),
        access: peer.access,
        keys: grants(&peer.keys),
        secrets: grants(&peer.secrets),
        write: grants(&peer.write),
        kept_from: Some(kept_from(&peer.rules)),
        folders: Some(peer.rules.iter().filter_map(folder).collect()),
        beyond: Some(beyond(&peer.rules)),
        other_rules: other_rules(&peer.rules),
        ask: peer.confirm,
    }
}

pub(crate) fn serving(settings: &ServeSettings) -> Serving {
    let shown = |path: &Option<PathBuf>| path.as_ref().map(|path| path.display().to_string());
    Serving {
        certificate: shown(&settings.certificate),
        certificate_key: shown(&settings.certificate_key),
        most_through: settings.most_through,
        most_links: settings.most_links,
        most_links_of_one: settings.most_links_of_one,
    }
}

pub(crate) fn serve(settings: &mut ServeSettings, wanted: &Serving) -> Result<(), String> {
    let path = |typed: &Option<String>| {
        let typed = typed.as_deref().map(str::trim).unwrap_or_default();
        let path = PathBuf::from(typed);
        match typed {
            "" => Ok(None),
            _ if path.is_absolute() => Ok(Some(path)),
            _ => Err(format!("{typed:?} is not a whole path")),
        }
    };
    settings.certificate = path(&wanted.certificate)?;
    settings.certificate_key = path(&wanted.certificate_key)?;
    settings.most_through = wanted.most_through;
    settings.most_links = wanted.most_links;
    settings.most_links_of_one = wanted.most_links_of_one;
    Ok(())
}

pub(crate) fn program(name: &str, program: &ProgramSettings) -> Program {
    Program {
        name: name.to_owned(),
        id: program.id.clone(),
        path: program.path.clone(),
        access: program.access,
        secrets: grants(&program.secrets),
        write: grants(&program.write),
        kept_from: Some(kept_from(&program.rules)),
        folders: Some(program.rules.iter().filter_map(folder).collect()),
        beyond: Some(beyond(&program.rules)),
        other_rules: other_rules(&program.rules),
        ask: program.confirm,
        by_key: program.by_key,
        runs_programs: Some(program.runs_programs),
    }
}

pub(crate) fn agents(settings: &AgentSettings) -> Agents {
    Agents {
        reveal: grants(&settings.reveal),
        run: match settings.run {
            RunPolicy::Never => Running::Never,
            RunPolicy::Allowlist => Running::Allowlist,
            RunPolicy::Any => Running::Any,
        },
        programs: settings.programs.clone(),
        accept_values: settings.accept_values,
        variables: settings.variables.clone(),
        write: grants(&settings.write),
        hosts: settings.hosts,
        arguments: Vec::new(),
        command: None,
    }
}

pub(crate) fn allow(settings: &mut AgentSettings, wanted: &Agents) -> Result<(), String> {
    settings.reveal = entries(&wanted.reveal)?;
    settings.run = match wanted.run {
        Running::Never => RunPolicy::Never,
        Running::Allowlist => RunPolicy::Allowlist,
        Running::Any => RunPolicy::Any,
    };
    settings.programs = named(&wanted.programs);
    settings.variables = named(&wanted.variables);
    settings.write = entries(&wanted.write)?;
    settings.hosts = wanted.hosts;
    settings.accept_values = wanted.accept_values;
    Ok(())
}

/// The names a person typed: trimmed, each once, none empty.
fn named(typed: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in typed.iter().map(|name| name.trim()) {
        if !name.is_empty() && !names.iter().any(|held| held == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// Carries what is granted of the vault `from` to its new name, or takes it away: a vault made under that name later is
/// another one.
pub(crate) fn moved(settings: &mut Settings, from: &str, to: Option<&str>) {
    let lists = [
        &mut settings.ssh_agent.keys,
        &mut settings.ssh_agent.confirm,
        &mut settings.agents.reveal,
        &mut settings.agents.write,
    ];
    let peers = settings
        .peers
        .values_mut()
        .flat_map(|peer| [&mut peer.keys, &mut peer.secrets, &mut peer.write]);
    let programs = settings
        .programs
        .values_mut()
        .flat_map(|program| [&mut program.secrets, &mut program.write]);
    for list in lists.into_iter().chain(peers).chain(programs) {
        list.retain_mut(|line| follows(line, from, to));
    }
    // What is kept from a peer stays kept from it under the new name.
    let peers = settings.peers.values_mut().map(|peer| &mut peer.rules);
    let programs = settings
        .programs
        .values_mut()
        .map(|program| &mut program.rules);
    for rules in peers.chain(programs) {
        rules.retain_mut(|rule| follows(&mut rule.on, from, to));
    }
}

/// Whether `line` stays: one about the vault `from` is about `to` from now on, or goes with it.
fn follows(line: &mut String, from: &str, to: Option<&str>) -> bool {
    let (vault, item) = split(line);
    if vault != from {
        return true;
    }
    let Some(to) = to else { return false };
    *line = match item {
        Some(item) => format!("{to}/{item}"),
        None => to.to_owned(),
    };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    #[test]
    fn a_line_survives_the_page() {
        let written = lines(&["home", "home/a", "work/folder/deep", "desk/lab/"]);
        assert_eq!(entries(&grants(&written)).unwrap(), written);
        let odd = Grant {
            vault: "a/b".to_owned(),
            item: None,
        };
        assert!(entries(&[odd]).is_err(), "it would name an item of `a`");
    }

    #[test]
    fn saving_the_keys_never_stops_asking_for_one_the_page_did_not_show() {
        let mut settings = SshAgentSettings {
            keys: lines(&["home", "work/one"]),
            confirm: lines(&["home/prod", "work"]),
            ..SshAgentSettings::default()
        };
        let mut page = offered(&settings, |_| true);
        let asked: Vec<bool> = page.keys.iter().map(|key| key.ask).collect();
        assert_eq!(asked, [false, true]);
        offer(&mut settings, &page).unwrap();
        assert_eq!(settings.confirm, ["work/one", "home/prod"]);
        page.keys.remove(0);
        page.keys[0].ask = false;
        offer(&mut settings, &page).unwrap();
        assert_eq!(settings.keys, ["work/one"]);
        assert!(settings.confirm.is_empty());
    }

    #[test]
    fn a_slip_in_what_is_asked_about_is_shown_as_asking_and_a_save_keeps_it() {
        for (key, slip) in [
            ("home/prod", "home/Prod"),
            ("home", "hme"),
            ("home", "hme/prod"),
        ] {
            let mut settings = SshAgentSettings {
                keys: lines(&[key]),
                confirm: lines(&[slip]),
                ..SshAgentSettings::default()
            };
            let page = offered(&settings, |vault| vault == "home");
            assert!(page.keys[0].ask, "{key} {slip}");
            offer(&mut settings, &page).unwrap();
            assert_eq!(settings.confirm, [key], "{slip}");
        }
        let named = SshAgentSettings {
            keys: lines(&["home/a", "home/b"]),
            confirm: lines(&["home/b"]),
            ..SshAgentSettings::default()
        };
        let page = offered(&named, |vault| vault == "home");
        let asked: Vec<bool> = page.keys.iter().map(|key| key.ask).collect();
        assert_eq!(
            asked,
            [false, true],
            "a line that names one key is for that one"
        );
    }

    #[test]
    fn what_is_granted_of_a_vault_goes_where_it_goes() {
        let mut settings = Settings::default();
        settings.ssh_agent.keys = lines(&["home", "homes/x"]);
        settings.ssh_agent.confirm = lines(&["home/a"]);
        settings.agents.reveal = lines(&["home/a"]);
        settings.agents.write = lines(&["home", "work/b"]);
        let peer = PeerSettings {
            secrets: lines(&["home/a", "work"]),
            write: lines(&["home"]),
            ..PeerSettings::default()
        };
        settings.peers.insert("laptop".to_owned(), peer);
        let kept = |on: &str| guacara::Rule {
            on: on.to_owned(),
            place: None,
            allow: Vec::new(),
            deny: lines(&["full"]),
        };
        let script = ProgramSettings {
            rules: Vec::from([kept("home"), kept("home/pin"), kept("homes")]),
            ..ProgramSettings::default()
        };
        settings.programs.insert("script".to_owned(), script);
        let kept_from = |settings: &Settings| -> Vec<String> {
            let rules = settings.programs["script"].rules.iter();
            rules.map(|rule| rule.on.clone()).collect()
        };
        moved(&mut settings, "home", Some("house"));
        assert_eq!(settings.ssh_agent.keys, ["house", "homes/x"]);
        assert_eq!(settings.agents.reveal, ["house/a"]);
        assert_eq!(settings.agents.write, ["house", "work/b"]);
        assert_eq!(settings.peers["laptop"].write, ["house"]);
        assert_eq!(kept_from(&settings), ["house", "house/pin", "homes"]);
        moved(&mut settings, "house", None);
        assert_eq!(kept_from(&settings), ["homes"]);
        assert_eq!(settings.ssh_agent.keys, ["homes/x"]);
        assert!(settings.ssh_agent.confirm.is_empty() && settings.agents.reveal.is_empty());
        assert_eq!(settings.agents.write, ["work/b"]);
        assert_eq!(settings.peers["laptop"].secrets, ["work"]);
        assert!(settings.peers["laptop"].write.is_empty());
    }

    #[test]
    fn what_is_kept_back_is_drawn_and_a_finer_rule_outlives_a_save() {
        let rule = |on: &str, allow: &[&str], deny: &[&str]| Rule {
            on: on.to_owned(),
            place: None,
            allow: lines(allow),
            deny: lines(deny),
        };
        let held = [
            rule("work", &[], &["full"]),
            rule("home/bank", &["item.see"], &["key.read", "key.use"]),
        ];
        let kept = kept_from(&held);
        assert_eq!(entries(&kept).unwrap(), ["work"]);
        assert_eq!(
            other_rules(&held),
            ["home/bank: allow item.see; deny key.read, key.use"]
        );
        let item = Grant {
            vault: "home".to_owned(),
            item: Some("pin".to_owned()),
        };
        let saved = rules(&held, Some(core::slice::from_ref(&item)), None, None).unwrap();
        assert_eq!(saved, [held[1].clone(), rule("home/pin", &[], &["full"])]);
        assert_eq!(kept_from(&saved), [item]);
        assert_eq!(rules(&held, None, None, None).unwrap(), held);
        let nameless = Grant {
            vault: String::new(),
            item: None,
        };
        assert!(rules(&held, Some(&[nameless]), None, None).is_err());
    }

    #[test]
    fn what_goes_beyond_the_levels_is_drawn_by_vault_and_item_and_the_rest_stays() {
        let rule = |on: &str, allow: &[&str], deny: &[&str]| Rule {
            on: on.to_owned(),
            place: None,
            allow: lines(allow),
            deny: lines(deny),
        };
        let held = [
            rule("work", &["session.use"], &[]),
            rule("home/bank", &["item.read", "item.lease"], &[]),
            rule("home", &[], &["full"]),
            rule("work", &["item.place"], &[]),
        ];
        let mut drawn = beyond(&held);
        assert_eq!(drawn.len(), 1);
        assert!(drawn[0].sessions && drawn[0].places && !drawn[0].options && !drawn[0].leases);
        assert_eq!(
            other_rules(&held),
            ["home/bank: allow item.read, item.lease"]
        );
        drawn[0].places = false;
        drawn.push(Beyond {
            vault: "home".to_owned(),
            item: Some("tv".to_owned()),
            leases: true,
            ..Beyond::default()
        });
        drawn.push(Beyond {
            vault: "work".to_owned(),
            item: Some("off".to_owned()),
            ..Beyond::default()
        });
        let saved = rules(&held, None, Some(&drawn), None).unwrap();
        let kept = [
            held[1].clone(),
            held[2].clone(),
            held[0].clone(),
            rule("home/tv", &["item.lease"], &[]),
        ];
        assert_eq!(saved, kept);
        assert_eq!(rules(&held, None, None, None).unwrap(), held);
    }

    #[test]
    fn a_folder_has_the_level_it_is_given_and_a_finer_rule_about_one_stays() {
        let finer = Rule {
            on: "work".to_owned(),
            place: Some("Ops".to_owned()),
            allow: lines(&["read"]),
            deny: Vec::new(),
        };
        let folders: Vec<FolderGrant> = [Access::None, Access::Read, Access::Modify, Access::Full]
            .into_iter()
            .map(|access| FolderGrant {
                vault: "work".to_owned(),
                folder: lines(&["Ops", "In/Out"]),
                access,
            })
            .collect();
        let held = core::slice::from_ref(&finer);
        let saved = rules(held, None, None, Some(&folders)).unwrap();
        assert_eq!(saved[1].place.as_deref(), Some("Ops/In\\/Out"));
        assert_eq!(saved[1].deny, ["full"]);
        let drawn: Vec<_> = saved.iter().filter_map(folder).collect();
        assert_eq!(drawn, folders);
        assert!(kept_from(&saved).is_empty(), "it is not the whole vault");
        assert_eq!(other_rules(&saved), ["work, in Ops: allow read"]);
        assert_eq!(rules(&saved, Some(&[]), Some(&[]), None).unwrap(), saved);
        assert_eq!(rules(&saved, None, None, Some(&[])).unwrap(), held);
        let top = FolderGrant {
            vault: "work".to_owned(),
            ..FolderGrant::default()
        };
        assert!(rules(held, None, None, Some(&[top])).is_err());
    }
}
