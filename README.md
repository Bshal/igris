# Igris: the lightweight browser for Windows

**Keep all your tabs open without slowing down your PC.**

Igris is a free, open source web browser that puts the tabs you aren't using to sleep. In our test it used about 60% less memory than other popular browsers. It also blocks ads and trackers. The download is only 2 MB and installs in seconds, with no account.

[**Download Igris for Windows**](https://github.com/Bshal/igris/releases/latest/download/Igris.exe)

Open the file and click **Install**. If Windows warns you first, click **Run**, or **More info** and then **Run anyway**. Windows does this for new apps it doesn't know yet. Only do this for a copy from this page.

![Igris, a lightweight web browser for Windows: unused tabs go to sleep, memory use drops by half, and a fake file is blocked](docs/demo.gif)

## Why it is different

Every open tab uses memory, even when you aren't looking at it. That is what slows a PC down.

**Igris keeps only the tabs you are using awake, usually 3 to 6.** The others stay in your list, asleep. Click one and it opens where you left it.

- **Tabs that use the most memory sleep first.**
- **Your work stays safe.** A tab stays awake if you are typing in it, on a call, playing sound, uploading or downloading.
- **You can see the savings.** Igris shows how much memory it uses and the percentage it is saving.

## About 60% less memory

With the same 14 heavy websites open on the same PC:

| Compared with | Igris uses |
|---|---|
| Edge | **58% less memory** |
| Chrome | **59% less memory** |
| Brave | **60% less memory** |

Igris kept 4 tabs awake; the others kept all 14. Average of 2 runs on Windows 11. Your result will depend on your PC and the tabs you use. [Run the test yourself](tests/versus.py).

Igris also opens quickly: a simple first page appears in about half a second.

## Private and safe

- Blocks many ads, trackers and coin miners before they load. One click turns it off for a site.
- Asks before it keeps a downloaded program, and refuses fake documents like `invoice.pdf.exe`.
- Warns about known scam sites through Microsoft SmartScreen.
- Has no account, no server and no usage tracking. Your history and bookmarks stay on your PC.
- Only installs updates signed by the maintainer, so a fake one is refused.

## Good to know

- **Switching from Chrome?** Your bookmarks and history come along. Passwords and extensions don't.
- **Engine:** Microsoft Edge WebView2, based on Chromium and kept up to date by Windows.
- **Windows only for now.** Made for Windows 11. It should also run on Windows 10, but that isn't tested yet. [Tell us](../../issues) if you try. There is no Mac or Linux version yet.
- **Updates take one click.** About once a day Igris asks GitHub if there is a newer version. It sends nothing about you or your browsing, and installs nothing until you click. You can turn this off in the menu.
- **Easy to remove.** Uninstall it from Windows Settings, under Apps. You can also run it without installing.
- **Not there yet:** extensions.
- **Not an antivirus.** Keep yours on.

## Contribute

Bug reports, ideas and code are welcome. [Start here](CONTRIBUTING.md). Found a security problem? [Report it privately](.github/SECURITY.md).

## License

[Mozilla Public License 2.0](LICENSE). Copyright © 2026 Bishal Chettri ([@bshal](https://github.com/bshal)). You may use, change and share the code. The Igris name and logo are not included. [Third-party licences](THIRD-PARTY.txt).
