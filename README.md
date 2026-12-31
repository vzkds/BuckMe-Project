# BuckMe Project

[Leia em português](README.pt-BR.md)

Personal finance for your PC and your phone, with the look of BuckMe, the banking app of *GTA VI*. Income, expenses, bills, spending limits and a mascot whose mood follows your money. The app itself is in Brazilian Portuguese.

Your data never goes through anyone else's server. You choose where it lives:

- **On the device only**, with a file to carry it from one device to another.
- **Online**, in a PostgreSQL database of your own, in sync on every device. It keeps working without internet.

## Download

Get the latest version on the [releases page](https://github.com/vzkds/BuckMe-Project/releases/latest).

| Device | File |
| --- | --- |
| Windows 10 or 11, 64-bit | `BuckMe-Windows.exe` |
| Android 8 or newer (ARM64, x86 and x64) | `BuckMe-Android.apk` |

The app tells you when a new version comes out and opens this page. It never downloads anything by itself.

## What is in here

| Folder | What it is |
| --- | --- |
| [`core/`](core) | The rules shared by every app, in Rust: accounts, bills, limits, exchange rates, data file and PostgreSQL sync |
| [`desktop/`](desktop/README.md) | Windows app, in Rust with egui |
| [`mobile/`](mobile/README.md) | Android app: screens in plain HTML, CSS and JavaScript over the same Rust core |

Everything is in one repository because the apps share the same rules, tables and file format: a change reaches all of them in the same commit.

## Contributing

Builds for macOS, Linux and iOS are welcome, and so are fixes. Read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

[PolyForm Noncommercial 1.0.0](LICENSE.md): use it, change it and share it for free, but not for commercial purposes. There is one [additional permission](NOTICE.md#additional-permission-for-businesses): companies and self-employed people may also use it, for free, to manage their own finances. Selling BuckMe or charging for it is never allowed. That makes the project source-available, not "open source" in the strict sense of the term.

This is a fan project. The BuckMe name, logo and mascot belong to Rockstar Games and Take-Two Interactive, which have no connection with it, and the license does not cover them. The details are in [NOTICE.md](NOTICE.md).
