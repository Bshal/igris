# Igris: a lightweight, fast and private web browser for Windows

**Keep hundreds of tabs. Only a few use your memory.**

Igris is a free, open source browser for Windows 11 with a built-in ad blocker and tracker blocker. It is one 2 MB file, written in Rust. There is nothing to install and no account to make.

[**Download Igris**](../../releases/latest) · [Why it is different](#why-it-is-different) · [Safety](#safety-that-stays-out-of-your-way) · [FAQ](#faq)

![Igris, a lightweight dark web browser for Windows 11 with a sidebar for tabs](docs/preview.png)

## Why it is different

In most browsers, a tab is a running program. Open 50 and your laptop slows down.

**In Igris, a tab is a saved place.** The pages you are using run. The others wait, and come back where you left them when you click.

- **Only 3 to 6 pages run at once.** Igris picks the number from your free memory. Pages it is protecting can add to that.
- **Heavy pages sleep first.** A heavy page can sleep after 1 minute in the background. A light one gets 10.
- **When every page sleeps, the web engine shuts down too.** Igris is then a tiny window with your list of pages.
- **You can see what you save.** The corner of the window shows something like `4 running · 573 MB · saving 52%`. The percentage compares it with running your resting pages too, and counts only pages Igris has measured on your PC since it opened.
- **Show it off.** *Make an Igris Card* in the menu copies a picture of your numbers, ready to paste into a post. It never contains a site, a title or an address, and nothing is sent.
- **Your work is protected.** Igris keeps a page awake when it sees text you haven't sent, an upload, a download, a call or sound.

## Measured, not promised

The same 10 websites, opened on the same Windows 11 laptop with 16 GB of memory:

| | Memory used | Processes | Time to first page |
|---|---|---|---|
| **Igris 0.2** | **668 to 702 MB** | 13 | 0.53 to 0.58 s |
| Edge | 1,391 to 1,474 MB | 34 to 35 | 0.58 s |
| Brave | 1,448 to 1,664 MB | 27 to 31 | 1.17 s |
| Chrome | 1,529 to 1,775 MB | 37 to 52 | 0.52 s |

That is less than half the memory. Igris gets there by running 4 of the 10 pages and letting the others wait; the other browsers had all 10 loaded. Fresh profiles, two memory runs each, counting every process including the web engine. Igris opens about as fast as Chrome, not faster. Your numbers will differ, so [run the test yourself](tests/versus.py).

With 500 saved pages, the Igris window still opens in about 60 milliseconds.

## Safety that stays out of your way

- **Fewer ads and trackers.** Many ads, trackers and coin miners are blocked before they load. One click turns this off for a site.
- **Programs ask first.** A downloaded program is held until you choose Keep. A program dressed up as a document, like `invoice.pdf.exe`, is refused.
- **Scam sites are stopped.** Known dangerous addresses are checked with Microsoft SmartScreen.
- **The address is always the real one.** A page can't show its own content under your bank's address.
- **Secure connections first.** A site without encryption opens only if you allow it.

## Move from Chrome in a minute

Igris brings over your Chrome bookmarks and history, even while Chrome is open. Passwords, sign-ins, cards and extensions can't be moved.

## FAQ

**Is Igris built on Chromium?**
It uses Microsoft Edge WebView2, the Chromium-based engine that comes with Windows 11. That is why Igris is so small, and why Microsoft keeps the engine patched. Everything around the engine is our own Rust code.

**Is it an antivirus?**
No. It blocks and warns, but it doesn't scan files or clean your PC. Keep Windows Security or your own antivirus on.

**Does it block every ad?**
No browser does. Ads that come from the video site itself can still appear.

**Does Igris collect my data?**
Igris itself doesn't. It has no account, no server and no usage tracking. Your pages, history and bookmarks stay on your PC. SmartScreen, a Microsoft service, checks addresses with Microsoft. You can turn it off in Windows. The web engine is also Microsoft's and follows your Windows privacy settings.

**Why does Windows warn me when I open it?**
The file isn't signed yet. You can compare its checksum with the one on the download page.

**What is missing?**
Chrome extensions, automatic updates and versions for Mac or Linux. "Continue with Facebook" may need blocking turned off on that site.

## Build from source
Made and tested on Windows 11 (Windows 10 is untested). Needs Rust, and the Visual Studio C++ build tools.

    cargo build --release        # target\release\igris.exe
    .\release.ps1                # dist\Igris.exe with its checksum, for publishing

If linking fails with LNK1104 the folder path is too long: set `CARGO_TARGET_DIR` to a short one.

## Test
The browser tests need Python 3 and drive the real browser.

    cargo test
    cargo build --profile quick --features testing
    python tests/browser.py target/quick/igris.exe    # sleeping, unsaved work, safety
    python tests/edge.py target/quick/igris.exe       # fake addresses, downloads, crashes, 500 pages
    python tests/core.py target/quick/igris.exe       # startup, ads, scams, memory (uses the internet)

## Where things are
| | |
|---|---|
| `src/app.rs` | every decision: pages, sleeping, questions, saving |
| `src/engine.rs` | the WebView2 engine and its hooks |
| `src/policy.rs` | which page sleeps or closes, and when |
| `src/safeurl.rs` | which addresses and downloads are allowed |
| `src/store.rs`, `src/import.rs` | saved pages, history, Chrome import |
| `src/main.rs`, `src/brand.rs`, `src/win.rs` | the window, drawing, Windows helpers |
| `shield/` | the block list |
| `src/card.rs` | the Igris Card picture |
| `art/`, `font/` | the new page's pictures and the font, built into the exe, and the tools that made the pictures |

Your data stays in `%LOCALAPPDATA%\Igris` (or `--data <folder>`): `igris.db` holds pages, history and bookmarks; `Engine` holds cookies, cache and saved passwords.

## Licence
Copyright © 2026 Bishal Chettri ([@bshal](https://github.com/bshal))

Igris is open source under the [Mozilla Public License 2.0](LICENSE). You may use, change and share it, also inside your own product. If you distribute a version with changes to these files, you must share those changed files under the same licence. The licence does not give anyone the right to use the Igris name or logo as their own brand.

Parts made by others keep their own licences, listed in [THIRD-PARTY.txt](THIRD-PARTY.txt). The font is Geist, under the SIL Open Font License ([font/OFL.txt](font/OFL.txt)).
