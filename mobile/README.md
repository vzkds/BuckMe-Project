# BuckMe for Android

The same finances as on the PC, laid out like the BuckMe app on the phone of the game. Android 8 or newer, on ARM64, x86 and x64.

## Screens

- **Home**: bank and cash cards, the mascot with the total and the next goal, and shortcuts to add, correct the balance, bills and limits. The "b" opens the menu.
- **Entry**: expense, income or transfer, with installments or "pay later". The category is guessed from the description.
- **Accounts, statement, bills and limits**, with the same rules as on the PC.
- **Settings**: appearance, language, main currency, mascot goals and data.

The exchange page exists only on the PC for now.

## Data

- **On the phone only**, or **online** in the same PostgreSQL as the PC. The export file is also the same.
- The connection string is encrypted with a key of the Android keystore.
- Screens, font and images are inside the APK. The internet is used only for PostgreSQL and to check for a new version.
- Uninstalling erases what is saved only on the phone: export it first.

## Build

```bash
./build.sh            # the three architectures in one file
./build.sh x86_64     # a single one, faster
```

It needs Rust with the targets `aarch64-linux-android`, `i686-linux-android` and `x86_64-linux-android`, JDK 21, and the Android SDK with NDK r30, build-tools 36 and platform 36. On Windows, run it in Git Bash. The settings are at the top of [`build.sh`](build.sh).

The first run creates a signing key. **Keep it safe**: without it, a new version does not install over the old one. It must never be committed.

To install over USB, turn on USB debugging on the phone and run `adb install -r BuckMe.apk`.

## Test without Android

```bash
cargo test
cargo run --bin preview -- test-data              # the screens at http://127.0.0.1:5178
cargo run --bin preview -- test-data 5178 ja-JP   # the same, in another language
```

## Structure

| Path | Contents |
| --- | --- |
| `src/app.rs` | State of the app and background sync |
| `src/commands.rs` | Each command of the screens, in JSON |
| `src/android.rs` | Bridge to Android |
| `ui/` | Screens in HTML, CSS and JavaScript, without libraries |
| `android/` | Window, vault and manifest |
