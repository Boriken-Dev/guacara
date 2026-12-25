# Changelog

All notable changes to this project are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `guacara-api`: the Guatiao kind `guacara_secrets` (`SecretProvider`: `describe`, `read`, `state`, `unlock`, `lock`,
  `list`, `write`, `remove`, `act`) and the object kind `guacara_host` (`Host::run`), with the models that cross
  them. Missing, locked, unavailable, waiting, refused and conflicting are an `Outcome` in the answer, never a fault.
  Every value is a `Secret<String>`, a slot that carries one answers a `Value` in wiped memory (`Answer`), and no
  model prints a value. `Reference` parses and prints `secret:<instance>/<item>#<field>`.
- `guacara-api` feature `testing`: `NoHost`, `Setup` and `suite`, the contract every provider passes.
- `guacara-api`: `include/guacara.kinds.json`, the description other languages' kinds are generated from; the
  kinds' tables and the models' required keys are pinned by a test.
- `guacara-secrets-memory` and its plugin library: a provider that keeps items in the instance, with a password that
  locks it, paging, revisions with `expect`, and `check_out` and `check_in` on lendable items.
