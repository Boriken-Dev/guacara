# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `guacara-api`: the Guatiao kind `guacara_secrets` (`SecretProvider`: `describe`, `read`, `state`, `unlock`, `lock`,
  `list`, `look`, `write`, `remove`, `act`) and the object kind `guacara_host` (`Host::run`), with the models that
  cross them. Missing, locked, unavailable, unreachable, waiting, refused, conflicting and ambiguous are an `Outcome`
  in the answer, never a fault; a word an older build does not know reads as `Outcome::Unknown`, which is not done.
  No answer defaults how it ended: one without its `outcome` (a `Lock` without its `state`) fails to decode. A field
  is secret unless it says `public`. Every value is a `Secret<String>`, a slot that carries one answers a `Value` in
  wiped memory (`Answer`), and no model prints a value. `Reference` parses and prints
  `secret:<instance>/<item>#<field>`.
- `guacara-api`: leases (a check out answers one; reads and check ins name it; checking in one already gone is
  done), writes that name no item, `create_only`, `drop` and `expect`, reads of the main field and `unless_revision`,
  listing by exact host, actions of the provider itself, a second step for `unlock`, and `Caller::on_behalf` and
  `deadline_ms`.
- `guacara-api` feature `testing`: `NoHost`, `NoisyHost`, `Setup` and `suite`, the contract every provider passes:
  capability flags agree with unsupported slots, revisions are never a digest of a value, and no answer quotes a
  program's output.
- `guacara-api`: `include/guacara.kinds.json`, the description other languages' kinds are generated from; the
  kinds' tables and the models' required keys are pinned by a test.
- `guacara-secrets-memory` and its plugin library: a provider that keeps items in the instance, with a password that
  locks it and `set_password` to change it, paging, revisions, and `check_out` and `check_in` with leases on
  lendable items.
