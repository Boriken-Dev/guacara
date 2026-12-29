//! What the settings grant, between the lines of the file (`vault`, `vault/item`) and what the app draws.

use alloc::borrow::ToOwned;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use guacara::{
    AgentSettings, PeerSettings, ProgramSettings, Rule, RunPolicy, Settings, SshAgentSettings,
};

use crate::model::{Agents, Grant, Machine, OfferedKey, Program, Running, SshKeys};

/// The vault and the item a line names.
fn split(entry: &str) -> (&str, Option<&str>) {
    match entry.split_once('/') {
        Some((vault, item)) => (vault, Some(item)),
        None => (entry, None),
    }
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
    rule.allow.is_empty() && matches!(rule.deny.as_slice(), [deny] if deny == "full")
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
        format!("{}: {}", rule.on, parts.join("; "))
    };
    rules
        .iter()
        .filter(|rule| !keeps_all(rule))
        .map(said)
        .collect()
}

/// `rules` with `kept_from` as the vaults and items kept back whole; the finer ones stay, and all do where it is absent.
pub(crate) fn rules(rules: &[Rule], kept_from: Option<&[Grant]>) -> Result<Vec<Rule>, String> {
    let Some(kept_from) = kept_from else {
        return Ok(rules.to_vec());
    };
    let finer = rules.iter().filter(|rule| !keeps_all(rule)).cloned();
    let kept = entries(kept_from)?.into_iter().map(|on| Rule {
        on,
        allow: Vec::new(),
        deny: Vec::from(["full".to_owned()]),
    });
    Ok(finer.chain(kept).collect())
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
            && keys.iter().any(|key| key == vault)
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
        access: peer.access,
        keys: grants(&peer.keys),
        secrets: grants(&peer.secrets),
        write: grants(&peer.write),
        kept_from: Some(kept_from(&peer.rules)),
        other_rules: other_rules(&peer.rules),
        ask: peer.confirm,
    }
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
        let written = lines(&["home", "home/a", "work/folder/deep"]);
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
        let saved = rules(&held, Some(core::slice::from_ref(&item))).unwrap();
        assert_eq!(saved, [held[1].clone(), rule("home/pin", &[], &["full"])]);
        assert_eq!(kept_from(&saved), [item]);
        assert_eq!(rules(&held, None).unwrap(), held);
        let nameless = Grant {
            vault: String::new(),
            item: None,
        };
        assert!(rules(&held, Some(&[nameless])).is_err());
    }
}
