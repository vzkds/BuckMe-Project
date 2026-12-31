# BuckMe for PC

Windows app in Rust with egui.

## Screens

| Page | What it does |
| --- | --- |
| Home | Cash and bank balances, the mascot, this month's bills and the months ahead |
| Dashboard | How much can still be spent, the month in plain sentences, limits and charts |
| Bills | Bills month by month. The balance only changes when a bill is paid |
| Accounts | Accounts, transfers, balance correction and a statement with the running balance |
| Transactions | Every transaction, with search, filters, installments and CSV import and export |
| Categories | Categories and monthly limits. What is left over adds to the next month |
| Exchange | What the money is worth in 22 currencies, and a converter |
| Settings | Language, main currency, theme, animations, start page, mascot goals, and where the data is saved |

Clicking a transaction in any list opens it to edit or delete. Lists sort by clicking the title of a column.

## Data

| Mode | How it works |
| --- | --- |
| Only on this PC | A local file. Export it here and import it on the phone, or the other way around |
| Online | Your own PostgreSQL. Changes go out at once and news is checked every 10 seconds |

- The connection string (`postgresql://user:password@host:port/database`) goes to the Windows Credential Manager, never to a file.
- The app creates its tables by itself, and warns before connecting without encryption.
- Offline changes stay on the PC. When the connection is back, the app asks before sending them and points out possible duplicates.
- Before anything is replaced, the previous data is saved in a file next to it.
- Exported files are not encrypted, and never include the connection.
- Exchange rates come from [AwesomeAPI](https://docs.awesomeapi.com.br/api-de-moedas), with [Frankfurter](https://frankfurter.dev) as a fallback. Only currency codes are sent.

## Build

Requires Rust on Windows, with either the MSVC or the GNU toolchain. Run inside `desktop/`:

```powershell
cargo build --release
```

The result is `target\release\BuckMe.exe`. Keep the project in a short path, such as `C:\dev\buckme`: long ones go over the 260 characters Windows allows.

## Test

```powershell
cargo test
```

| Variable | Effect |
| --- | --- |
| `BUCKME_TEST_PG` | PostgreSQL address for the sync tests, which are skipped without it. They create and drop databases named `t_*`: never point it to a real one |
| `BUCKME_TEST_NET=1` | Includes the test that fetches real exchange rates |
| `BUCKME_SCREENSHOTS=<folder>` | Saves screenshots of every page there |
| `BUCKME_DATA=<folder>` | Opens the app with the data of another folder |
| `BUCKME_LANGUAGE=de-DE` | Opens the app as if Windows were in that language |
| `BUCKME_WINDOW=960x640` | Opens the app in another size |

## Structure

| Path | Contents |
| --- | --- |
| `src/main.rs` | Opens the window |
| `src/app.rs` | Frame of the app: title bar, header, footer, saving and CSV |
| `src/app/*.rs` | One file per page, plus `cloud.rs` (sync), `dialogs.rs`, `transition.rs`, `widgets.rs` and `theme.rs` |
| `src/charts.rs` | Donut, gauge and bar charts |
| `src/preferences.rs` | Preferences of this PC |
| `src/vault.rs` | Connection string in the Credential Manager |
| `assets/` | Font, icons and mascot |
