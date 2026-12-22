# Contributing to Strata

Thanks for helping. Bug reports, fixes, documentation and new features are all
welcome. For anything bigger than a small fix, please open an issue first so we
can agree on the approach before you spend time on it.

## Original work

Contributions must be your own original work: don't copy code, assets or text from other editors or projects whose licenses don't allow it. Openly licensed grammars, color schemes and fonts are fine when their
license allows it and they are credited in Help ▸ Licenses.

## Building and testing

You need Rust stable (install it from <https://rustup.rs>). On Linux, also
install the development packages listed in `.github/workflows/build.yml`.

```sh
cargo build                                    # debug build
cargo run -- path/to/file.rs                   # or a folder
cargo test                                     # unit tests and headless UI tests
cargo clippy --all-targets -- -D warnings      # must be clean
```

On macOS, also check that the Windows build still compiles (install the target
once with `rustup target add x86_64-pc-windows-msvc`):

```sh
cargo clippy --target x86_64-pc-windows-msvc -- -D warnings
```

To build a Windows zip locally from a Mac (with `brew install mingw-w64` and
`rustup target add x86_64-pc-windows-gnu`), run `scripts/package-windows.sh`.
`scripts/package-macos.sh` builds `Strata.app` and a DMG.

The repository is not formatted with `rustfmt`; please match the style of the
surrounding code instead of reformatting files.

### Tests that enforce project rules

`cargo test` also checks things that are easy to forget:

- **Dependencies:** every crate in `Cargo.toml` needs a credit in
  `src/app/more.rs` (`LICENSES`), and `assets/third-party-licenses.tsv` must
  match `Cargo.lock`. After changing dependencies, run
  `scripts/third-party-licenses.sh`. On Dependabot's pull requests the
  `licenses` workflow does that by itself.
- **The manual:** every page in `docs/manual/` must parse, every link and
  anchor must resolve, every setting must be documented and every command must
  appear on the shortcuts page.
- **Color schemes:** every scheme must meet the contrast requirements.

### Language servers, Review Changes, the terminal, notes, AI helpers and plugins

- **Language servers:** the tests use a small fake server in
  `src/lsp/fake.rs` (the test binary starts itself as the server; see
  `fake::config`), so `cargo test` needs no real servers. If a test needs a
  new answer, teach the fake server rather than relying on an installed one.
  To try real servers, run
  `STRATA_LSP_REAL=/tmp/lsp cargo test --release lsp_real_servers -- --nocapture`:
  it drives rust-analyzer (and clangd, when installed) through the window and
  saves a screenshot of each step in that folder. Add
  `STRATA_LSP_REPO=<a file in a big Rust project>` to try hover and Go to
  Definition there too, and `STRATA_LSP_SHOTS=/tmp/lsp` saves screenshots
  from the popup tests.
- **Review Changes:** the tests make throwaway Git repositories
  (`review::tests::temp_repo`) and skip themselves when `git` isn't
  installed. Moving files to the Trash (`src/claim.rs`) calls a hook between
  its steps (`trash_listed_with`), so tests can swap a file at the worst
  moment; use it for new race tests instead of sleeping.
- **Terminal:** the link and Send to Terminal tests run a real `/bin/sh` (and
  `python3`, when it's installed).
- **Notes:** the tests write small vaults to a temporary folder
  (`src/app/notes_tests.rs`); add a `.obsidian` folder when a test needs
  Obsidian's settings. Never point a test at a real vault. To check speed on
  10,000 generated notes (indexing, typing while it indexes, the `[[` list),
  run `cargo test --release notes_bench -- --ignored --nocapture`.
- **Runnable code blocks:** the tests run real `sh` blocks (and `python3`,
  when it's installed) in temporary folders, never in your terminal's shell.
  `STRATA_RUN_SHOTS=/tmp/run cargo test --release run_block_shots` saves
  screenshots of a REPL tab and of a block that's refused for its hidden
  characters.
- **Git sync for notes:** the tests make a bare "remote" and two clones of
  it in a temporary folder (`notes::sync::repo_tests::fixture`), run Git
  with a configuration of their own (`git_env`) so your global Git settings
  never apply, and skip themselves when `git` isn't installed. Never point a
  test at a real vault or remote.
- **AI helpers:** `cargo test` never touches the network or the keychain. The
  tests talk to a fake OpenAI-compatible or Anthropic server on 127.0.0.1
  (`ai::http::tests::FakeServer`) and a fake `claude` script, and keys go to
  an in-memory store. `STRATA_TEST_KEYCHAIN=1 cargo test keychain` also tries
  the real macOS Keychain or Windows Credential Manager (it saves and removes
  one test item). `STRATA_AI_SHOTS=/tmp/ai cargo test --release ai_shots`
  saves screenshots of the consent question, a streamed answer and Settings ▸
  AI Helpers; add `STRATA_AI_LIVE_MODEL=llama3.2` to also ask a real Ollama on
  `localhost:11434` for a summary.
- **Plugins:** the tests use a fake plugin in `src/plugins/fake.rs` (the
  test binary starts itself as the plugin), so `cargo test` needs no Python
  or Node; teach it new commands rather than relying on a real interpreter.
  The two examples in `examples/plugins` are also run through the window
  when `python3` and `node` are installed. Plugins get a settings folder of
  their own in each test, never yours.
- **Hidden characters:** tests draw the window with U+202E in file names,
  text, status messages, the palette and plugin output, and fail if the raw
  character reaches the screen (`hidden_ui::no_surface_draws_a_raw_hidden_character`
  and the plugin tests). New places that show text from files, servers,
  plugins or models should draw it with `hidden::label`, `hidden::widget` or
  `hidden::job`, and get a check like those.

## Coding conventions

- Keep changes focused; one topic per pull request.
- Prefer the existing helpers and patterns in the module you're changing.
- Comments explain why, not what. Doc comments on public items are short and
  concrete.
- User-facing text: sentence case, plain words, "macOS" (not "Mac OS"),
  ⌘-style shortcuts in the macOS manual and Ctrl+ elsewhere (use
  `{{key:command_id}}` in the manual so both are filled in). Command palette
  names and menu items are the exception: they use title case
  ("Terminal: Send to Terminal"), like the existing ones.
- Never log file contents or clipboard text; paths and errors only.
- Strata makes no network connections except the opt-in update check, the
  opt-in AI helpers (issue #10, `src/ai`) and Git sync for notes, which runs
  the user's own `git` against their own remote in vaults they turned it on
  for (issue #12, `src/notes/sync.rs`). Don't add any without discussing it in
  an issue first. Git commands that change a repository or reach a remote
  belong in `notes::sync` only; everything else uses the hardened read-only
  helpers in `src/git.rs`.
- New settings go in `Settings`, `src/settings_meta.rs` and the manual's
  Settings Reference (tests keep the three in step).
- Every new command needs a name in the command palette and an entry on the
  manual's shortcuts page.

## Screenshots

The app can render whole frames off screen with wgpu (no window needed), which
the tests use for screenshots:

```sh
scripts/readme-screenshots.sh                                  # README images → docs/screenshots/
STRATA_HEADLESS_SHOTS=/tmp/shots cargo test --release headless_shots   # manual scenes
STRATA_HEADLESS_SHOTS=/tmp/shots cargo test --release notes_shots      # notes mode
STRATA_UI_SHOTS=/tmp/shots cargo test --release ui_shots               # window chrome at odd sizes
STRATA_TERMINAL_SHOTS=/tmp/shots cargo test --release terminal_shots   # terminal rendering
```

Scenes are saved as PPM; convert with `sips -s format png` (macOS) or
ImageMagick's `magick`. The README scenes live in
`src/app/headless/readme_shots.rs` and use sample projects written to a
temporary folder, so no personal paths appear; the language server scene uses
the fake server, the notes scene a made-up vault, and the AI scene the fake AI
server (shown as a local Ollama), so they look the same on every machine and
nothing goes over the network. The Git sync scene pushes only to a bare
repository in the temporary folder, with a Git configuration of its own, and
the plugins scene installs the two examples into a throwaway settings folder
(`/tmp/strata-readme-shots`) and needs `python3` to run Word Count. Keep README images
under 400 KB each. Look at every image after regenerating them, and if an
unchanged scene differs only by noise, keep the old file.

## Pull request checklist

- [ ] `cargo test` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` is clean.
- [ ] The Windows target still compiles (CI checks this too).
- [ ] User-visible changes are documented in `docs/manual/` and noted under
      `[Unreleased]` in `CHANGELOG.md`.
- [ ] New dependencies are credited and `scripts/third-party-licenses.sh` was
      run.
- [ ] The change is your own original work (see [Original work](#original-work)).

By contributing, you agree that your contributions are licensed under the
[MIT License](LICENSE). Please also follow our
[Code of Conduct](CODE_OF_CONDUCT.md).
