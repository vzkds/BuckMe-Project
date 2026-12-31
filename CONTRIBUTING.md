# Contributing

Thank you for helping. Every pull request is built and tested by GitHub Actions and reviewed before it is merged.

## Conventions

- Everything in the repository is in English: code, comments, file names, database tables, documentation and commit messages.
- Text shown to the user is written in English in the code, in short and simple sentences, and translated in [`core/locales/`](core/locales).
- Commit messages start with a verb: `Add the Linux build`, `Fix the balance of a deleted account`.
- One subject per pull request, with a test when the change touches a rule in `core/`.
- Rules live in `core/`. The apps only draw and ask.

## Languages

Each file in [`core/locales/`](core/locales) is one language, for the PC and the phone at once. `texts` maps the English text to the translation and `formats` says how that language writes dates, months and amounts. A better word is a one-line pull request.

**A new text** goes through a macro, so the tests can find it:

| In Rust | In `mobile/ui/app.js` |
| --- | --- |
| `t!("Save")`, `t!("Paid {name}", name = x)` | `t('Save')`, `t('Paid {name}', { name: x })` |
| `tn!(n, "{n} bill", "{n} bills")` | `tn(n, '{n} bill', '{n} bills')` |

Then add it to every file in `core/locales/`. The tests fail if a language lacks a text, has one that nobody uses, or loses a `{value}`. Plurals are a list with as many forms as the language has: one in Japanese, three in Ukrainian.

**A new language** takes three steps:

1. Copy a file of `core/locales/`, name it with the code of the language (`ko.json`), and translate it.
2. Add it to `FILES` in [`core/src/i18n.rs`](core/src/i18n.rs), and to the plural rules there if it needs its own.
3. Open the app with `BUCKME_LANGUAGE=ko` and check that the longest texts fit. The font of the app covers the Latin, Greek and Cyrillic alphabets.

## Adding a platform

macOS, Linux and iOS builds are open for anyone to try:

- **macOS and Linux**: `desktop/` uses egui, which runs on both. What is specific to Windows is the credential vault (`src/vault.rs`), the icon (`build.rs`), "open the data folder" and following the system theme.
- **iOS**: `mobile/` keeps the screens in `ui/` and the logic in Rust. An iOS app needs a WebView window and a small bridge like `src/android.rs`.

Add a job to [`.github/workflows/build.yml`](.github/workflows/build.yml) that builds the app and uploads it as an artifact named `BuckMe-<platform>`. The connection password must always go to the secure storage of the system, never to a file.

## Versions

One number for every platform, `MAJOR.MINOR.PATCH`, in [`core/Cargo.toml`](core/Cargo.toml):

| Change | Example |
| --- | --- |
| Fixes | 1.0.0 → 1.0.1 |
| New features | 1.0.1 → 1.1.0 |
| The data stops working with older versions | 1.1.0 → 2.0.0 |

To publish, change the version in that file, commit it and push a tag with the same number:

```bash
git tag v1.0.1
git push origin v1.0.1
```

GitHub builds everything, checks the number and the signature, and publishes the release. The apps then show the update button.

The Android signing key stays out of the repository. The workflow reads it from the `ANDROID_KEYSTORE` (base64) and `ANDROID_KEYSTORE_PASSWORD` secrets. Pull requests from forks cannot read them and get a temporary signature.

## License of contributions

By contributing you agree that your work is distributed under the [license of the project](LICENSE.md), including the [additional permission for businesses](NOTICE.md#additional-permission-for-businesses). Only send code and images that you have the right to share.
