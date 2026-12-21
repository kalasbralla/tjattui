# Contributing to tjattui

Thank you for your interest. Bug reports, ideas and pull requests are welcome.

## Humans and agents

- Contributions by humans are welcome.
- Contributions by agents are welcome too. The rules are the same.
- An agent must read [AGENTS.md](AGENTS.md) first. It has the commands, the shape of the code
  and the record of each design decision.
- You are responsible for a pull request that you open, also when an agent wrote it. Run it
  and look at the result before you send it.

## Report a bug or ask for a feature

Open an [issue](https://github.com/kalasbralla/tjattui/issues/new/choose) and use a template.

For a bug, give:

- the version or the commit, and how you installed it (cargo or Nix)
- your terminal and your WeeChat version
- the steps, what you expected and what you got
- the exact error text. A connection error shows after `failed:` in the setup and after
  `down:` in the header

Do not put your relay password, your relay address or private chat lines in an issue. For a
security problem, do not open an issue. See [SECURITY.md](SECURITY.md).

## Build

tjattui is made for Linux.

With Nix:

```sh
nix develop                    # a shell with cargo, rustc, clippy and rustfmt
cargo build --release
```

Without Nix, install Rust 1.90 or newer and a C compiler. Then:

```sh
cargo build --release
```

## Test

```sh
nix develop -c cargo test      # the unit tests
```

To try the client, you do not need an IRC account. `scripts/demo.sh` starts a WeeChat with a
made-up chat and a relay on `127.0.0.1:9411` (it needs Nix). It prints the command that
connects tjattui to it:

```sh
scripts/demo.sh
# in a second terminal:
TJATTUI_URL=tcp://127.0.0.1:9411 TJATTUI_PASSWORD=demo cargo run --release
```

Ctrl-C stops the demo and deletes its temp folder.

To test without a window (for example as an agent), run the client in tmux and read the
screen with `capture-pane`. [AGENTS.md](AGENTS.md#test-live-in-tmux) has the steps.

## Checks

A pull request must pass one command. CI runs the same one
([.github/workflows/ci.yml](.github/workflows/ci.yml)).

```sh
nix flake check
```

It builds the package with the unit tests, and runs clippy, the format checks, the end to end
test and the build of the home-manager module. For a fast answer while you work:

```sh
nix develop -c cargo fmt
nix develop -c cargo clippy --all-targets -- -D warnings
nix develop -c cargo test
```

CI also installs from source without Nix and runs `cargo audit`.

A flake build uses only the files that git tracks. Run `git add` on a new file first.

## Pictures

If your change changes the look, make the pictures of the README again:

```sh
scripts/screens.sh
```

The script needs Nix, the font JetBrainsMono Nerd Font and an emoji font. It runs tjattui in
foot in a headless sway, so no window opens. Look at each picture before you commit it.

## Send a pull request

1. Fork the repo and make a branch from `main`.
2. Make one logical change. Keep it small.
3. Add a unit test for new logic that has no screen.
4. Add a line to `CHANGELOG.md` under `[Unreleased]` if a user can see the change.
5. If you change a design decision, change its line in [AGENTS.md](AGENTS.md#decisions).
   Update the README if a key, a config key or an error text changes.
6. Run the checks.
7. Open the pull request and fill in the template.

### Commit style

- A short subject in the imperative that says what changed: `Add search with jump`,
  `Fix panics in small windows`.
- Put the reason in the body when the subject does not make it clear.

### Code style

- Use the simplest solution that works. No abstraction for one use.
- Few comments, at most 2 lines. Give a link when a spec is the reason.
- No secret, real host name or real nick in a file or a test.

## Make a release

For the maintainer:

1. Set `version` in `Cargo.toml`, and run `nix develop -c cargo check` to update `Cargo.lock`.
   The Nix package reads the same version.
2. In `CHANGELOG.md`, change `[Unreleased]` to `[X.Y.Z] - <date>` and add a new, empty
   `[Unreleased]`. Update the links at the end of the file and the table in `README.md`.
3. Run `nix flake check`, commit and push.
4. Push the tag: `git tag -a vX.Y.Z -m "tjattui X.Y.Z" && git push origin vX.Y.Z`. The release workflow does the rest.

## License

Your contribution gets the [MIT license](LICENSE) of the project.
