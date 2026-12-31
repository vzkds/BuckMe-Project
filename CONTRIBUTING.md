# Contributing

Thank you for helping. Every pull request is built and tested by GitHub Actions and reviewed before it is merged.

## Conventions

- Code, comments, file names, documentation and commit messages are in English.
- Text shown to the user is in Brazilian Portuguese, in short and simple sentences.
- Commit messages start with a verb: `Add the Linux build`, `Fix the balance of a deleted account`.
- One subject per pull request, with a test when the change touches a rule in `core/`.
- Rules live in `core/`. The apps only draw and ask.

### Names that stay in Portuguese

The first versions were written in Portuguese, and the names they stored are still in people's files and databases. Renaming one would hide their data, so the code uses English names and `#[serde(rename = "...")]` keeps the stored ones:

- the tables and columns of PostgreSQL (`contas`, `lancamentos`, `valor_centavos`...)
- the keys of the data files, and the file names `copia-local.json`, `ajustes.json`, `cotacoes.json`, `dados.json` and `antes-de-*.json`
- the entry `Cofrinho` in the Windows Credential Manager, and the names inside `Vault.java`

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
