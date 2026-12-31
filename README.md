<p align="center">
  <img src="docs/images/banner.jpg" alt="BuckMe on a PC and on a phone, with its mascot sitting on piles of money" width="100%">
</p>

<p align="center">
  <a href="https://github.com/vzkds/BuckMe-Project/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/vzkds/BuckMe-Project?label=version&color=4a1fa8"></a>
  <a href="https://github.com/vzkds/BuckMe-Project/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/vzkds/BuckMe-Project/build.yml?branch=main&label=build"></a>
  <img alt="Windows and Android" src="https://img.shields.io/badge/runs%20on-Windows%20%7C%20Android-8a2be2">
  <img alt="Made with Rust" src="https://img.shields.io/badge/made%20with-Rust-b7410e">
</p>

<p align="center">
  <b><a href="https://github.com/vzkds/BuckMe-Project/releases/latest">Download</a></b> ·
  <a href="#features">Features</a> ·
  <a href="#where-your-data-lives">Your data</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="README.pt-BR.md">Português</a>
</p>

BuckMe is a personal finance app for your PC and your phone, with the look of BuckMe, the banking app of *GTA VI*. Write down what comes in and what goes out, and it shows what is left to spend, which bills are coming and where the money went. The mascot's mood follows your balance.

It is free, has no ads and needs no account.

<p align="center">
  <img src="docs/images/desktop.gif" alt="Adding an expense on the PC, then going through the dashboard, bills, categories and the dark theme" width="720">
  <br><br>
  <img src="docs/images/phone.gif" alt="Adding an expense on the phone, then opening bills, limits and the dark theme" width="280">
</p>

## Features

- **Bank and cash, apart.** As many accounts as you want, transfers between them, and a way to correct a balance that drifted.
- **Bills.** Installments and future bills, month by month. The balance only changes when you pay.
- **Limits.** Choose how much to spend on each category. What is left over goes to the next month, and so does what you overspend.
- **The month in plain sentences.** What went over the limit, what weighed the most, and how much can still be spent.
- **22 currencies**, bitcoin included, with rates that update by themselves and a converter. On the PC only, for now.
- **11 languages.** English, Spanish, Portuguese, French, German, Italian, Turkish, Russian, Ukrainian, Japanese and Chinese. It starts in the language of your device, and you can change it in Settings.
- **A mascot with goals.** You decide how much money makes it broke, tight, fine or loaded.
- **Light and dark themes**, search, filters, charts, and CSV import and export.

### On the PC

| | |
| --- | --- |
| ![Dashboard with what can still be spent, the month in short and the limits](docs/images/desktop-dashboard.png) | ![Bills of each month, paid and to pay](docs/images/desktop-bills.png) |
| ![Home page in the dark theme](docs/images/desktop-dark.png) | ![Mascot goals in the settings](docs/images/desktop-mascot.png) |

### On the phone

![New expense, bills, limits and the home page in the dark theme](docs/images/phone.png)

### In your language

![The phone app in Japanese, German and Russian](docs/images/languages.png)

<sub>Every amount in these images is made up.</sub>

## Download

| Device | File |
| --- | --- |
| Windows 10 or 11, 64-bit | [`BuckMe-Windows.exe`](https://github.com/vzkds/BuckMe-Project/releases/latest/download/BuckMe-Windows.exe) |
| Android 8 or newer (ARM64, x86 and x64) | [`BuckMe-Android.apk`](https://github.com/vzkds/BuckMe-Project/releases/latest/download/BuckMe-Android.apk) |

There is nothing to install on Windows: open the file and use it. Windows and Android warn that the app does not come from a store. Both files are built by [GitHub Actions](https://github.com/vzkds/BuckMe-Project/actions) from the code in this repository.

To update, put the new version over the old one and your data stays in place. The app tells you when a new version is out and opens the releases page. It never downloads anything by itself.

## Where your data lives

It never goes through a server of ours. On the first run you choose:

| | How it works |
| --- | --- |
| **On the device only** | A file on your PC or phone. Export it from one device and import it on the other |
| **Online** | A PostgreSQL database of your own, in sync on every device. It keeps working without internet and asks before sending what you did offline |

For the online mode, any PostgreSQL works: paste its connection string once and the app creates the tables. The string is kept in the Windows Credential Manager or protected by the Android keystore, never in a plain file.

## What is in here

| Folder | What it is |
| --- | --- |
| [`core/`](core) | The rules shared by both apps, in Rust: accounts, bills, limits, exchange rates, languages, data file and PostgreSQL sync |
| [`desktop/`](desktop/README.md) | Windows app, in Rust with egui |
| [`mobile/`](mobile/README.md) | Android app: screens in plain HTML, CSS and JavaScript over the same Rust core |

## Contributing

Fixes, translations and builds for macOS, Linux and iOS are welcome. A new language is one JSON file. Start with [CONTRIBUTING.md](CONTRIBUTING.md), or [open an issue](https://github.com/vzkds/BuckMe-Project/issues) to report a problem or suggest something.

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md): use it, change it and share it for free, but not for commercial purposes. There is one [additional permission](NOTICE.md#additional-permission-for-businesses): companies and self-employed people may also use it, for free, to manage their own finances. Selling BuckMe or charging for it is never allowed. That makes the project source-available, not "open source" in the strict sense of the term.

This is a fan project. The BuckMe name, logo and mascot belong to Rockstar Games and Take-Two Interactive, which have no connection with it, and the license does not cover them. The details are in [NOTICE.md](NOTICE.md).
