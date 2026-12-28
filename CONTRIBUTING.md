# Contributing to Igris

Thank you for helping. You don't need to write code to be useful.

## Ways to help

| You want to | Do this |
|---|---|
| Report a bug or a site that breaks | [Open a bug report](../../issues/new/choose) |
| Suggest something | [Open an idea](../../issues/new/choose) |
| Tell us about Windows 10 | Try Igris there and open a bug report, even if all went well |
| Fix something small | Send a pull request |
| Build a feature | Open an idea first and wait for a yes, so your work isn't wasted |
| Report a security problem | [Tell us privately](.github/SECURITY.md), never in an issue |

## Set up

You need Windows, [Rust](https://rustup.rs) and the Visual Studio C++ build tools. The browser tests also need Python 3.

```powershell
git clone https://github.com/Bshal/igris
cd igris
cargo run
```

If linking fails with `LNK1104`, the folder path is too long. Move the project to a shorter one, like `C:\igris`.

## Test

```powershell
cargo fmt
cargo test
cargo build --profile quick --features testing
python tests/browser.py target/quick/igris.exe
python tests/edge.py target/quick/igris.exe
python tests/core.py target/quick/igris.exe
python tests/update.py target/quick/igris.exe
python tests/setup.py target/quick/igris.exe
```

The last five open and control a real Igris window, so leave the mouse and keyboard alone while they run. `core.py` needs the internet. To run one group, add its name: `python tests/edge.py target/quick/igris.exe downloads`.

## What we accept

A change goes in when all of these are true:

1. **It does one thing**, and the pull request says why.
2. **It stays light.** No new dependency without a strong reason. If it could affect memory or speed, show the numbers before and after with `tests/versus.py`.
3. **It never weakens safety or privacy.** No tracking, no accounts, no data sent anywhere.
4. **It never loses a person's work**, such as text they haven't sent or their saved tabs.
5. **It is tested.** A bug fix comes with a test that fails without it.
6. **You understand it.** You may use AI tools, but you must be able to explain every line.

We will say no to toolbars, news feeds, sponsored content, crypto, or anything that keeps running in the background without a reason.

## How a change gets in

1. Fork the repository and make a branch.
2. Open a pull request and fill in the short form.
3. GitHub checks the formatting, runs the quick tests and builds the app.
4. [@bshal](https://github.com/bshal) reviews it, runs the browser tests, then merges it, asks for changes or explains why not.
5. It ships in the next release.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): `fix: keep the page awake during a call`.

By sending a change you confirm that you wrote it or have the right to share it, and that it is under the [Mozilla Public License 2.0](LICENSE), like the rest of Igris.

## Where things are

| Path | What it does |
|---|---|
| `src/app.rs` | Every decision: pages, sleeping, questions, saving |
| `src/policy.rs` | Which page sleeps, and when |
| `src/engine.rs` | The web engine and its hooks |
| `src/safeurl.rs` | Which addresses and downloads are allowed |
| `src/store.rs`, `src/import.rs` | Saved pages, history, Chrome import |
| `src/main.rs`, `src/brand.rs`, `src/win.rs`, `src/card.rs` | The window, drawing, the Igris Card |
| `shield/` | Ad and tracker rules |
| `art/`, `font/`, `res/` | Pictures, font and icon built into the app |
| `tests/` | Tests that drive the real browser |

Your own data is in `%LOCALAPPDATA%\Igris`. Use `--data <folder>` to try things without touching it.
