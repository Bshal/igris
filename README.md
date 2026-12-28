# Igris: the lightweight browser for Windows

**100 tabs open. 4 running.**

Igris is a fast, private, open source web browser that uses very little memory. It has a built-in ad blocker and tracker blocker, and it is one 2 MB file. Nothing to install, no account.

[**Download Igris for Windows**](../../releases/latest)

![Igris, a lightweight private web browser for Windows with a low memory tab sidebar](docs/preview.png)

## Why it is different

In other browsers, a tab is a running program. **In Igris, a tab is a saved place.**

- **Only 3 to 6 pages run.** The rest sleep, and return to where you left them when you click.
- **Heavy pages sleep first.** When every page sleeps, the web engine shuts down too.
- **Your work stays safe.** A page with unsent text, a call, sound, an upload or a download is kept awake.
- **You see what you save.** The corner of the window shows it live, like `4 running · 573 MB · saving 52%`.

## Less than half the memory

The same 10 websites on the same laptop:

| Browser | Memory (RAM) | First page opens in |
|---|---|---|
| **Igris** | **685 MB** | 0.55 s |
| Edge | 1,433 MB | 0.58 s |
| Brave | 1,556 MB | 1.17 s |
| Chrome | 1,652 MB | 0.52 s |

Igris ran 4 of the 10 pages; the others had all 10 loaded. Average of 2 runs with Igris 0.2 on Windows 11, 16 GB. [Run the test yourself](tests/versus.py).

## Private and safe

- Blocks many ads, trackers and coin miners before they load. One click turns it off for a site.
- Asks before it keeps a downloaded program, and refuses fake documents like `invoice.pdf.exe`.
- Warns about known scam sites through Microsoft SmartScreen.
- Has no account, no server and no usage tracking. Your history and bookmarks stay on your PC.

## Good to know

- **Switching from Chrome?** Your bookmarks and history come along. Passwords and extensions don't.
- **Engine:** Microsoft Edge WebView2, based on Chromium and kept up to date by Windows.
- **Windows 11.** It should also run on Windows 10, but nobody has tested that yet. [Tell us](../../issues) if you try.
- **Not there yet:** extensions, automatic updates, Mac and Linux.
- **Windows may warn you** when you open it, because the file isn't signed yet. A checksum is on the download page.
- **Not an antivirus.** Keep yours on.

## Contribute

Bug reports, ideas and code are welcome. [Start here](CONTRIBUTING.md). Found a security problem? [Report it privately](.github/SECURITY.md).

## License

[Mozilla Public License 2.0](LICENSE). Copyright © 2026 Bishal Chettri ([@bshal](https://github.com/bshal)). You may use, change and share the code. The Igris name and logo are not included. [Third-party licences](THIRD-PARTY.txt).
