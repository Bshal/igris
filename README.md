# Igris: the lightweight browser for Windows

**Keep all your tabs open without slowing down your PC.**

Igris is a free, open source web browser that puts the tabs you aren't using to sleep. In our test it used less than half the memory of Chrome. It also blocks ads and trackers. It is one small file (2 MB), with nothing to install and no account.

[**Download Igris for Windows**](../../releases/latest)

![Igris, a lightweight web browser for Windows: unused tabs go to sleep, memory use drops by half, and a fake file is blocked](docs/demo.gif)

## Why it is different

Every open tab uses memory, even when you aren't looking at it. That is what slows a PC down.

**Igris keeps only the tabs you are using awake, usually 3 to 6.** The others stay in your list, asleep. Click one and it opens where you left it.

- **Tabs that use the most memory sleep first.**
- **Your work stays safe.** A tab stays awake if you are typing in it, on a call, playing sound, uploading or downloading.
- **You can see the savings.** Igris shows how much memory it uses and the percentage it is saving.

## Less than half the memory

The same 14 heavy websites on the same laptop, including YouTube, Google Maps, Reddit, Amazon and Figma:

| Browser | Memory (RAM) | First page opens in |
|---|---|---|
| **Igris** | **1,614 MB** | 0.55 s |
| Edge | 3,834 MB | 0.58 s |
| Chrome | 3,955 MB | 0.52 s |
| Brave | 4,032 MB | 1.17 s |

Igris kept 4 tabs awake (Google Maps, Figma, Reddit and eBay); the other browsers kept all 14. Your number depends on which tabs you use: with lighter tabs awake, Igris used 861 MB. Average of 2 runs on Windows 11, 16 GB. Opening time was measured with a simple test page. [Run the test yourself](tests/versus.py).

## Private and safe

- Blocks many ads, trackers and coin miners before they load. One click turns it off for a site.
- Asks before it keeps a downloaded program, and refuses fake documents like `invoice.pdf.exe`.
- Warns about known scam sites through Microsoft SmartScreen.
- Has no account, no server and no usage tracking. Your history and bookmarks stay on your PC.

## Good to know

- **Switching from Chrome?** Your bookmarks and history come along. Passwords and extensions don't.
- **Engine:** Microsoft Edge WebView2, based on Chromium and kept up to date by Windows.
- **Windows only for now.** Made for Windows 11. It should also run on Windows 10, but that isn't tested yet. [Tell us](../../issues) if you try. There is no Mac or Linux version yet.
- **Not there yet:** extensions and automatic updates.
- **Windows may warn you** when you open it, because the file isn't signed yet. A checksum is on the download page.
- **Not an antivirus.** Keep yours on.

## Contribute

Bug reports, ideas and code are welcome. [Start here](CONTRIBUTING.md). Found a security problem? [Report it privately](.github/SECURITY.md).

## License

[Mozilla Public License 2.0](LICENSE). Copyright © 2026 Bishal Chettri ([@bshal](https://github.com/bshal)). You may use, change and share the code. The Igris name and logo are not included. [Third-party licences](THIRD-PARTY.txt).
