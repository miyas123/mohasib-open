**English** | [العربية](README.ar.md)

# Mohasib Open

Offline accounting and point of sale for small shops, on Windows and Android. The interface is in Arabic.

It covers sales, purchases, returns, customer and supplier debts, installments, cheques, stock in several warehouses, cash boxes, payroll and financial reports, in any currency. Every operation is posted as a balanced double entry.

There is no account, no server and no cloud. Data stays on your device, employee devices sync with the manager's device directly over the shop's Wi‑Fi, and a backup is a file you keep.

| | |
|---|---|
| ![Home](docs/images/home.png) | ![Point of sale](docs/images/sell.png) |

## Get it

- **Ready builds:** [latest release](https://github.com/miyas123/mohasib-open/releases/latest) (Windows installer, Android APK)
- **Source, with PowerShell:**

```powershell
irm https://github.com/miyas123/mohasib-open/archive/refs/heads/main.zip -OutFile mohasib-open.zip; Expand-Archive mohasib-open.zip .; cd mohasib-open-main
```

## Run from source

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22 or newer.

```bash
npm run dev        # the app in a browser at http://127.0.0.1:8080, with the real core
npm install
npx tauri dev      # the desktop app
npx tauri build    # the Windows installer
```

Android, signing and releases: [docs/BUILD.md](docs/BUILD.md).

## Build on top of it

The core is a separate Rust library that knows nothing about the interface. You send it a command and JSON, and it returns JSON:

```rust
let app = App::open(dir, 47321)?;
app.call("setup_manager", json!({"shop_name": "My shop", "name": "Owner"}))?;
let tea = app.call("item_save", json!({"name": "Tea", "cur": "USD", "price": "3", "cost": "2", "qty": "10"}))?;
app.call("sale", json!({"lines": [{"item": tea["id"], "qty": "4"}]}))?;
```

Try it with `cargo run -p mohasib-core --example quickstart`. All commands, with their fields, permissions and examples: [docs/API.md](docs/API.md).

| Folder | Contents |
|---|---|
| `core/` | The accounting core in Rust and SQLite: ledger, reports, permissions, Wi‑Fi sync, backup |
| `app/` | The Tauri 2 shell for Windows and Android |
| `ui/` | The interface in plain HTML, CSS and JavaScript, with no libraries |
| `tests/` | Browser test, two-device test, and tests that drive the built apps |

How it works:

- Every change is an operation in an append-only log. State is rebuilt from that log, so nothing is deleted: a mistake is reversed by another operation.
- Money, quantities and rates are integers, so there are no rounding errors.
- The manager's device decides the order of operations and checks each employee's permissions. Devices that were offline catch up and end in the same state.
- Messages between devices are encrypted with a key unique to each device, handed over by QR code.

The full design is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (Arabic).

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) shows how to run the tests, and adds a command and a report step by step. Report security problems privately, as in [SECURITY.md](SECURITY.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Internet use

The app makes one kind of request on its own: it downloads a public daily list of currency rates ([currency-api](https://github.com/fawazahmed0/exchange-api)) and sends nothing with it. Offline, you type the rates yourself. The Syrian pound rate is always typed by the manager.

## Tests

```bash
npm test               # core
npm run test:devices   # manager and employee devices, every scenario, twice
npm run test:audit
npm run test:ui        # needs Playwright
```

Results, and what has not been tested, are in [docs/TESTING.md](docs/TESTING.md).

## About

This is the owner's first project. Claude Code built it under the owner's supervision. Greetings to everyone who uses it or builds on it.

[MIT licence](LICENSE): use it, change it and sell it, and keep the copyright notice. The Alexandria font is under the [SIL Open Font License](ui/fonts/OFL.txt).
