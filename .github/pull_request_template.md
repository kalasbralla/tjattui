## What changed

<!-- One or two sentences. What can a user do or see now? -->

## Why

<!-- The problem or the issue number, for example "Fixes #12". -->

## Checks

- [ ] `nix develop -c cargo fmt --check`
- [ ] `nix develop -c cargo clippy --all-targets -- -D warnings`
- [ ] `nix develop -c cargo test` (new logic has a unit test)
- [ ] `nix flake check`
- [ ] I ran the client and looked at the change (`scripts/demo.sh` gives a relay with a made-up chat)
- [ ] If the look changed: I made the pictures again with `scripts/screens.sh`
- [ ] If a user can see the change: `CHANGELOG.md` has a line under `[Unreleased]`
- [ ] If a decision, a key, a config key or an error text changed: `AGENTS.md` and `README.md` are correct
- [ ] No password, real host name or real nick is in the change

<!-- This project is AI-coded. A pull request by an agent is welcome. The person who opens it
is responsible for it. -->
