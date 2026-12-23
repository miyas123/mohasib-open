# Core API

The interface talks to the core through one function: `App::call(command, arguments)` in [`core/src/api.rs`](../core/src/api.rs). This page describes all 112 commands. Anything the app does, your program can do with them.

The commands, fields and permissions were taken from the code, and every example below is a real request and its real reply. `core/tests/api_docs.rs` fails when a command is missing here.

- [How to call](#how-to-call)
- [Input values](#input-values)
- [Values in replies](#values-in-replies)
- [Common fields](#common-fields)
- [Warnings and `force`](#warnings-and-force)
- [Permissions](#permissions)
- [All commands](#all-commands)
- [Reports](#reports)

## How to call

From Rust. `App::open` opens (or creates) the database in a folder; the second argument is the port on which the manager's device serves sync:

```rust
let app = mohasib_core::App::open(dir, 47321)?;
app.call("setup_manager", json!({"shop_name": "My shop", "name": "Owner"}))?;
let items = app.call("items", json!({"q": "tea"}))?;
```

`App::open` starts the sync service of the device, and nothing else. To download currency rates and write a daily copy as well, use `App::open_with` with an `auto::Config`.

Over HTTP, for development, `npm run dev` serves the same commands. It is not a server for real use: it has no access control of its own.

```bash
curl -d '{"q": "tea"}' http://127.0.0.1:8080/api/items
```

In the Tauri app, the interface calls `invoke('call', {cmd, args})`.

A command returns JSON or an error. The error is a text in Arabic, written to be shown to the user as it is. Over HTTP it is status 400 with `{"error": "..."}`. A command that fails records no operation.

## Input values

Arguments are one JSON object. Unknown fields are ignored. Text is trimmed.

Empty text means the same as a missing field, except where a command changes an existing record and keeps the fields that are not sent: there, empty text clears the field.

| Type | Write it as | Notes |
|---|---|---|
| text | `"Tea"` | |
| amount | `"12.5"` | Text or a JSON number, up to 2 decimals. Arabic digits and separators work: `"١٢٫٥"` |
| quantity | `"1.250"` | The same, up to 3 decimals |
| decimal | `"43.15"` | The same, up to 6 decimals |
| currency | `"USD"` | Three capital letters. `SYP` and `USD` always work; add others with [`currency_save`](#currency_save) first |
| sums | `{"SYP": "1000", "USD": "5"}` | An amount for each currency |
| date | `"2026-12-31"` | `31-12-2026` and `/` work too. Days start at midnight, UTC+3 |
| month | `"2026-12"` | |
| boolean | `true` | A JSON boolean only; anything else is ignored and the default is used |
| whole number | `"3"` | Text or a JSON number |
| JSON number | `20` | A JSON number only; text is ignored and the default is used |
| id | `"3f0c..."` | Text returned by another command. Built-in ids: warehouse `main`, and account codes such as `1101` (cash, pounds), `1102` (cash, dollars), `1103` (bank), `3101` (capital). [`accounts`](#accounts) lists all of them |

## Values in replies

Stored numbers are integers, so there are no rounding errors:

| Value | Unit | Example |
|---|---|---|
| Amounts and prices | × 100 | `1250` is 12.50 |
| Quantities (`qty`, `min_qty`, `pack_factor`, `packs`, `have`, stock balances) | × 1000 | `1500` is 1.5 |
| `cost_m` and `ucost`, precise unit costs | × 100,000 | `197143` is 1.97143 |
| `rate`, pounds for one dollar | × 100 | `1300000` is 13,000 |
| `per` and `live`, units for one dollar | × 1,000,000 | `43150000` is 43.15 |
| `tax_pct` in `terms`, `commission` of a person, `pct` | × 100 | `500` is 5% |
| Times (`at`, `due`, `from`, ...) | ms since 1970, UTC | `1798057646732` |

An amount in several currencies is an object such as `{"SYP": 2800000, "USD": 1200}`. Currencies with zero are left out, so `{}` is zero. The core never adds two currencies together.

In the examples, ids are replaced with readable names (`tea-id`), lists are cut to their first entry, and long text is cut with `...`.

## Common fields

- `date`: the date of the document, today or earlier. Only the manager may send it, and it cannot fall in a closed period (`lock` in [`settings`](#settings)). Default: now. Commands that record something say *Also accepts*.
- `day_start`: every command that returns the [`status`](#status) object accepts it, with the meaning described there.

## Warnings and `force`

Some operations are refused at first because they are probably a mistake. The error starts with one of these texts. Ask the user, then send the same request with `"force": true`:

| The error starts with | Meaning |
|---|---|
| `سيصبح المخزون سالباً` | The stock would become negative |
| `سيصبح الصندوق سالباً` | A cash box would become negative |
| `سقف الدين` | The customer would pass the debt limit (manager only; employees are refused) |
| `البيع بخسارة` | An item is sold below its cost (manager only) |

`force` skips all of them at once. A sale puts all of its warnings in one message.

## Permissions

Three kinds of user exist:

- **Manager**: the owner on the manager's device, or a staff member marked `manager` who is signed in on it. Every command is allowed. If an owner PIN is set, the device must be unlocked first.
- **Employee**: anyone else. Commands marked *Any user* always work. The others need a permission that the manager gives with [`staff_save`](#staff_save), and the employee must be signed in with a PIN.
- On an employee's device, a staff member marked `manager` has all employee permissions and sees costs, but commands marked *Manager only* still work on the manager's device alone.

| Permission | Allows |
|---|---|
| `price` | Selling at another price, or choosing the price tier |
| `discount` | Discounts on sales |
| `purchase` | Purchases, purchase returns and purchase orders |
| `return` | Returns from customers |
| `edit` | Changing a sale (`replaces`) |
| `delete` | Voiding sales, their returns and payments received |
| `expense` | Paying expenses |
| `reports` | Staff reports, and seeing what other people recorded |

Employees never receive costs or profits: the fields `cost`, `cost_m`, `cv`, `ucost`, `costs`, `profit` and `profits` are removed from their replies. The manager can narrow what they see further with `staff_view`:

- `nodebt`: no balances. [`customer`](#customer), [`installments`](#installments) and the debt reports are refused.
- `stock`: only [`items`](#items), [`item_get`](#item_get), [`categories`](#categories), [`scan`](#scan), [`warehouses`](#warehouses), [`currencies`](#currencies), [`sync`](#sync), [`rejected_clear`](#rejected_clear) and the commands that need no sign-in work.

Permissions are checked when the command is called, and again by the manager's device when an employee's operation arrives.

## All commands

| Section | Commands |
|---|---|
| [Setup and session](#setup-and-session) | [`status`](#status), [`setup_manager`](#setup_manager), [`pair_join`](#pair_join), [`users`](#users), [`login`](#login), [`logout`](#logout), [`settings`](#settings), [`pair_code`](#pair_code), [`devices`](#devices), [`device_revoke`](#device_revoke), [`sync`](#sync) |
| [Backup and sample data](#backup-and-sample-data) | [`backup_export`](#backup_export), [`backup_import`](#backup_import), [`backup_done`](#backup_done), [`local_backup`](#local_backup), [`demo_load`](#demo_load), [`demo_clear`](#demo_clear) |
| [Items and stock](#items-and-stock) | [`items`](#items), [`item_get`](#item_get), [`item_save`](#item_save), [`items_import`](#items_import), [`item_archive`](#item_archive), [`item_card`](#item_card), [`categories`](#categories), [`scan`](#scan), [`barcode_new`](#barcode_new), [`price_change`](#price_change), [`stock_add`](#stock_add), [`stock_set`](#stock_set), [`write_off`](#write_off), [`stocktake`](#stocktake) |
| [Warehouses and transfers](#warehouses-and-transfers) | [`warehouses`](#warehouses), [`warehouse_save`](#warehouse_save), [`warehouse_delete`](#warehouse_delete), [`stock_transfer`](#stock_transfer), [`stock_move`](#stock_move), [`transfers`](#transfers) |
| [Production](#production) | [`recipes`](#recipes), [`recipe_save`](#recipe_save), [`recipe_archive`](#recipe_archive), [`assemble`](#assemble), [`productions`](#productions) |
| [Customers and vendors](#customers-and-vendors) | [`customers`](#customers), [`customer`](#customer), [`customer_save`](#customer_save), [`customer_archive`](#customer_archive) |
| [Sales and purchases](#sales-and-purchases) | [`sale_calc`](#sale_calc), [`sale`](#sale), [`purchase`](#purchase), [`sale_return`](#sale_return), [`purchase_return`](#purchase_return), [`free_return`](#free_return), [`sales`](#sales), [`purchases`](#purchases), [`sale_get`](#sale_get), [`purchase_get`](#purchase_get), [`doc_get`](#doc_get), [`invoices`](#invoices), [`quotes`](#quotes), [`quote_save`](#quote_save), [`quote_cancel`](#quote_cancel) |
| [Money](#money) | [`payment`](#payment), [`vendor_payment`](#vendor_payment), [`debt`](#debt), [`vendor_debt`](#vendor_debt), [`expense`](#expense), [`income`](#income), [`box_add`](#box_add), [`box_take`](#box_take), [`box_close`](#box_close), [`transfer`](#transfer), [`exchange`](#exchange), [`journal_add`](#journal_add), [`vouchers`](#vouchers), [`voucher_get`](#voucher_get), [`accounts`](#accounts), [`account_save`](#account_save), [`account_delete`](#account_delete), [`boxes`](#boxes), [`currencies`](#currencies), [`currency_save`](#currency_save), [`currency_delete`](#currency_delete), [`currencies_live`](#currencies_live) |
| [Cheques](#cheques) | [`checks`](#checks), [`check_add`](#check_add), [`check_act`](#check_act) |
| [Cash-drawer shifts](#cash-drawer-shifts) | [`shifts`](#shifts), [`shift_open`](#shift_open), [`shift_close`](#shift_close) |
| [Installment plans](#installment-plans) | [`installments`](#installments), [`installment_plan`](#installment_plan), [`installment_pay`](#installment_pay), [`installment_edit`](#installment_edit), [`installment_cancel`](#installment_cancel) |
| [Staff and payroll](#staff-and-payroll) | [`staff`](#staff), [`staff_names`](#staff_names), [`staff_save`](#staff_save), [`salary_pay`](#salary_pay), [`advance`](#advance) |
| [Fixed assets](#fixed-assets) | [`assets`](#assets), [`asset_buy`](#asset_buy), [`asset_edit`](#asset_edit), [`depreciate`](#depreciate), [`asset_dispose`](#asset_dispose) |
| [Control and reports](#control-and-reports) | [`review_queue`](#review_queue), [`review`](#review), [`audit`](#audit), [`void`](#void), [`rejected_clear`](#rejected_clear), [`dashboard`](#dashboard), [`alerts`](#alerts), [`report`](#report) |


## Setup and session

### `status`

State of this device: whether it is set up, who is signed in, sync and backup state, and the shop settings. The UI calls it on start and after most changes. It works before setup and while the device is locked, but then returns only the fields up to `daily_backup`.

- **Permission:** No sign-in needed.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `day_start` | JSON number | no | Start of today in ms, used for `today` (sales since then). Default 0, which counts every sale |

- **Returns:** An object: `setup`, `role` (`manager`, `employee` or empty), `locked` (a PIN is needed), `has_users`, `owner_pin` (a PIN is set), `shop_name`, `device_name`, `version`, `last_sync`, `pending` (operations not yet sent to the manager), `syncing`, `sync_error`, `server_port`, `manager_addr` and `daily_backup` (`dir`, `at`, `error`). When someone is signed in, also: `user` (`id`, `name`, `manager`, `boss`, `perms`, `wh`, `cash`), the fields of [`settings`](#settings) as text, `rate`, `curs` (as `mine` in [`currencies`](#currencies)), `warehouses` (their number), `rejected` (operations the manager refused), `last_backup`, `demo` (operations recorded after loading sample data, or `null`), `today` (`count` and `total` of sales) and `review` (operations waiting for review).

**Example**

```json
{ "day_start": 1798000000000 }
```

```json
{
  "setup": true, "role": "manager", "locked": false, "has_users": true, "owner_pin": false,
  "shop_name": "My shop", "device_name": "Owner", "version": "1.0.0", "last_sync": null, "pending": 0,
  "syncing": false, "sync_error": null, "server_port": 48700, "manager_addr": null,
  "daily_backup": { "dir": null, "at": null, "error": null },
  "user": { "id": null, "name": "Owner", "manager": true, "boss": true, "perms": [], "wh": "", "cash": "" },
  "phone": "", "address": "", "base_cur": "", "doc_cur": "", "tax_no": "", "tax_pct": "", "footer": "",
  "logo": "", "lock": "", "staff_view": "", "remind_on": "", "remind_days": "", "remind_time": "",
  "remind_text": "", "rate": 1300000,
  "curs": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 13000000000, "auto": false }],
  "warehouses": 2, "rejected": [], "last_backup": null, "demo": null,
  "today": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 } }, "review": 0
}
```

### `setup_manager`

Turns a new device into the manager's device and creates the shop.

- **Permission:** No sign-in needed.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `shop_name` | text | **yes** | Shop name |
| `name` | text | **yes** | Name of the person or device; it is shown as the author of operations |

- **Returns:** The same object as [`status`](#status).

**Example**

```json
{ "shop_name": "My shop", "name": "Owner" }
```

```json
{
  "setup": true, "role": "manager", "locked": false, "has_users": false, "owner_pin": false,
  "shop_name": "My shop", "device_name": "Owner", "version": "1.0.0", "last_sync": null, "pending": 0,
  "syncing": false, "sync_error": null, "server_port": 48711, "manager_addr": null,
  "daily_backup": { "dir": null, "at": null, "error": null },
  "user": { "id": null, "name": "Owner", "manager": true, "boss": true, "perms": [], "wh": "", "cash": "" },
  "phone": "", "address": "", "base_cur": "", "doc_cur": "", "tax_no": "", "tax_pct": "", "footer": "",
  "logo": "", "lock": "", "staff_view": "", "remind_on": "", "remind_days": "", "remind_time": "",
  "remind_text": "", "rate": 0,
  "curs": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 0, "auto": false }],
  "warehouses": 1, "rejected": [], "last_backup": null, "demo": null, "today": { "count": 0, "total": {} },
  "review": 0
}
```

### `pair_join`

Turns a new device into an employee's device, using the code shown on the manager's device, then runs a first sync. Both devices must be on the same network. If only the first sync fails, pairing still succeeds and `sync_error` in the reply says why.

- **Permission:** No sign-in needed.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `code` | text | **yes** | Pairing code from [`pair_code`](#pair_code). It works once |
| `name` | text | **yes** | Name of the employee or device |

- **Returns:** The same object as [`status`](#status).

**Example**

```json
{ "code": "MHwAACAr5u4s...", "name": "Sara" }
```

```json
{
  "setup": true, "role": "employee", "locked": false, "has_users": true, "owner_pin": false,
  "shop_name": "My shop", "device_name": "Sara", "version": "1.0.0", "last_sync": 1798057880510,
  "pending": 0, "syncing": false, "sync_error": null, "server_port": null, "manager_addr": "192.0.2.2:48750",
  "daily_backup": { "dir": null, "at": null, "error": null },
  "user": { "id": null, "name": "Sara", "manager": false, "boss": false, "perms": [], "wh": "", "cash": "" },
  "phone": "", "address": "", "base_cur": "", "doc_cur": "", "tax_no": "", "tax_pct": "", "footer": "",
  "logo": "", "lock": "", "staff_view": "", "remind_on": "", "remind_days": "", "remind_time": "",
  "remind_text": "", "rate": 1300000,
  "curs": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 13000000000, "auto": false }],
  "warehouses": 2, "rejected": [], "last_backup": null, "demo": null, "today": { "count": 0, "total": {} },
  "review": 0
}
```

### `users`

People who can sign in on this device: active staff who have a PIN. For the sign-in screen, so it works while the device is locked.

- **Permission:** No sign-in needed.
- **Input:** none.
- **Returns:** A list of `{id, name}`.

**Example**

```json
{}
```

```json
[{ "id": "sara-id", "name": "Sara" }]
```

### `login`

Signs in with a PIN. After five wrong attempts the device waits 30 seconds. An employee's device stays signed in after a restart; the manager's device asks again if the owner has set a PIN.

- **Permission:** No sign-in needed.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `staff` | id | on an employee's device | Who is signing in. Empty on the manager's device means the shop owner |
| `pin` | text | if that person has a PIN | 4 to 8 digits |

- **Returns:** The same object as [`status`](#status).

**Example**

```json
{ "staff": "sara-id", "pin": "1234" }
```

```json
{
  "setup": true, "role": "manager", "locked": false, "has_users": true, "owner_pin": false,
  "shop_name": "My shop", "device_name": "Owner", "version": "1.0.0", "last_sync": null, "pending": 0,
  "syncing": false, "sync_error": null, "server_port": 48860, "manager_addr": null,
  "daily_backup": { "dir": null, "at": null, "error": null },
  "user": {
    "id": "sara-id", "name": "Sara", "manager": false, "boss": false, "perms": ["discount"], "wh": "",
    "cash": ""
  },
  "phone": "", "address": "", "base_cur": "", "doc_cur": "", "tax_no": "", "tax_pct": "", "footer": "",
  "logo": "", "lock": "", "staff_view": "", "remind_on": "", "remind_days": "", "remind_time": "",
  "remind_text": "", "rate": 1300000,
  "curs": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 13000000000, "auto": false }],
  "warehouses": 2, "rejected": [], "last_backup": null, "demo": null, "today": { "count": 0, "total": {} },
  "review": 0
}
```

### `logout`

Signs out the current person.

- **Permission:** No sign-in needed.
- **Input:** none.
- **Returns:** The same object as [`status`](#status).

**Example**

```json
{}
```

```json
{
  "setup": true, "role": "manager", "locked": false, "has_users": true, "owner_pin": false,
  "shop_name": "My shop", "device_name": "Owner", "version": "1.0.0", "last_sync": null, "pending": 0,
  "syncing": false, "sync_error": null, "server_port": 48960, "manager_addr": null,
  "daily_backup": { "dir": null, "at": null, "error": null },
  "user": { "id": null, "name": "Owner", "manager": true, "boss": true, "perms": [], "wh": "", "cash": "" },
  "phone": "", "address": "", "base_cur": "", "doc_cur": "", "tax_no": "", "tax_pct": "", "footer": "",
  "logo": "", "lock": "", "staff_view": "", "remind_on": "", "remind_days": "", "remind_time": "",
  "remind_text": "", "rate": 1300000,
  "curs": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 13000000000, "auto": false }],
  "warehouses": 2, "rejected": [], "last_backup": null, "demo": null,
  "today": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 } }, "review": 0
}
```

### `settings`

Saves shop settings. Send only the fields to change; the rest stay as they are.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `shop_name` | text | no | Shop name; empty is ignored |
| `phone` | text | no | Printed on invoices |
| `address` | text | no | Printed on invoices |
| `rate` | amount | no | Syrian pounds for one US dollar |
| `name` | text | no | Name of this device |
| `owner_pin` | text | no | Owner's PIN, 4 to 8 digits; empty removes it. Stays on this device: it is neither synced nor backed up |
| `base_cur` | currency | no | Main currency shown in the UI |
| `doc_cur` | currency | no | Default currency of new invoices in the UI |
| `tax_no` | text | no | Tax number printed on invoices |
| `tax_pct` | amount | no | Default tax percent for the UI, 0 to 100 |
| `footer` | text | no | Text at the end of invoices |
| `logo` | text | no | Logo as a data URL, up to 200,000 characters |
| `lock` | date | no | Closes the books: nothing can be recorded or voided on or before this day. Empty opens them |
| `staff_view` | text | no | What employees see: empty or `full`, `nodebt` (no balances), `stock` (items and quantities only) |
| `remind_on` | boolean | no | Debt reminders in the UI |
| `remind_days` | text | no | Debt age for a reminder, in days |
| `remind_time` | text | no | Reminder time |
| `remind_text` | text | no | Reminder message |

- **Returns:** The same object as [`status`](#status).

**Example** (reply shortened to the fields that matter here)

```json
{ "rate": "13500", "phone": "0900000000", "tax_pct": "5" }
```

```json
{ "shop_name": "My shop", "rate": 1350000, "phone": "0900000000", "tax_pct": "5" }
```

### `pair_code`

Creates a one-time code that pairs an employee's device. A new code cancels the previous one. Fails when the device is not on a network.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** `{code, svg, addr, expires}`: the code as text and as a QR image in SVG, the address of this device, and the time the code expires (15 minutes).

**Example**

```json
{}
```

```json
{ "code": "MHwAACAr_gKz...", "svg": "<?xml versio...", "addr": "192.0.2.2:49120", "expires": 1798058780465 }
```

### `devices`

Paired employee devices.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, name, revoked, last_seen, added}`.

**Example**

```json
{}
```

```json
[
  {
    "id": "dev-id", "name": "Sara's phone", "revoked": false, "last_seen": 1798057880526,
    "added": 1798057880523
  }
]
```

### `device_revoke`

Stops an employee's device: its next sync is refused.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Device id from [`devices`](#devices). An unknown id changes nothing |

- **Returns:** The new list, as in [`devices`](#devices).

**Example**

```json
{ "id": "dev-id" }
```

```json
[
  {
    "id": "dev-id", "name": "Sara's phone", "revoked": true, "last_seen": 1798057880518,
    "added": 1798057880504
  }
]
```

### `sync`

On an employee's device: syncs with the manager now and waits for the result. A device also syncs by itself every 20 seconds and after each change.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** The same object as [`status`](#status).

**Example** (reply shortened to the fields that matter here)

```json
{}
```

```json
{
  "role": "employee", "last_sync": 1798057880542, "pending": 0, "syncing": false, "sync_error": null,
  "manager_addr": "192.0.2.2:49510"
}
```

## Backup and sample data

### `backup_export`

Makes a complete backup of the shop. The UI then writes it to a file.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** `{name, data}`: a suggested file name and the file in Base64.

**Example**

```json
{}
```

```json
{ "name": "mohasib-2026-12-23.mhb", "data": "H4sIAAAAAAAC..." }
```

### `backup_import`

Restores a backup. On a device that is not set up it needs no sign-in and makes it the manager's device. On a manager's device it replaces the data there.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `data` | text | **yes** | File content in Base64 |

- **Returns:** The same object as [`status`](#status).

**Example** (reply shortened to the fields that matter here)

```json
{ "data": "H4sIAAAAAAAC..." }
```

```json
{ "setup": true, "role": "manager", "shop_name": "My shop" }
```

### `backup_done`

Notes that the user has saved a backup file; `last_backup` in [`status`](#status) becomes now.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** An empty object.

**Example**

```json
{}
```

```json
{}
```

### `local_backup`

Writes the daily copy to the backup folder now. The folder exists on Windows only; elsewhere the command does nothing.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** The same object as [`status`](#status).

**Example** (reply shortened to the fields that matter here)

```json
{}
```

```json
{ "role": "manager", "daily_backup": { "dir": "/tmp/docgen-backups", "at": 1798057880700, "error": null } }
```

### `demo_load`

Fills an empty shop with sample data. Refused once anything other than settings is recorded, or when a device is paired.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** An empty object.

**Example**

```json
{}
```

```json
{}
```

### `demo_clear`

Deletes the sample data and everything recorded after it, and returns to an empty shop with the same name. Refused when there is no sample data.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** The same object as [`status`](#status).

**Example** (reply shortened to the fields that matter here)

```json
{}
```

```json
{ "setup": true, "shop_name": "My shop", "demo": null }
```

## Items and stock

### `items`

Items, by name.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `q` | text | no | Search words (name, code, barcode); spelling variants of Arabic letters match |
| `all` | boolean | no | Include archived items |

- **Returns:** A list of items with the fields of [`item_save`](#item_save), and `qty` (all warehouses together), `cost` and `cost_m` (average unit cost), `last_sale` and `archived` (0 or 1). With more than one warehouse, `stock` lists `{wh, name, qty}`.

**Example**

```json
{ "q": "tea" }
```

```json
[
  {
    "id": "tea-id", "name": "Tea 400 g", "unit": "قطعة", "cur": "USD", "price": 300, "qty": 66000,
    "cost": 197, "cost_m": 197143, "barcode": "6291041500213", "min_qty": 5000, "archived": 0,
    "last_sale": 1798057879676, "code": "", "category": "Drinks", "pack_unit": "carton",
    "pack_factor": 12000, "pack_barcode": "", "pack_price": 0, "price2": 280, "price3": 0, "expiry": "",
    "shelf": "", "specs": "", "stock": [{ "wh": "branch-id", "name": "Branch", "qty": 10000 }]
  }
]
```

### `item_get`

One item, with its quantity in each warehouse.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Item |

- **Returns:** The item, as in [`items`](#items), always with `stock`.

**Example**

```json
{ "id": "tea-id" }
```

```json
{
  "id": "tea-id", "name": "Tea 400 g", "unit": "قطعة", "cur": "USD", "price": 300, "qty": 66000, "cost": 197,
  "cost_m": 197143, "barcode": "6291041500213", "min_qty": 5000, "archived": 0, "last_sale": 1798057879676,
  "code": "", "category": "Drinks", "pack_unit": "carton", "pack_factor": 12000, "pack_barcode": "",
  "pack_price": 0, "price2": 280, "price3": 0, "expiry": "", "shelf": "", "specs": "",
  "stock": [{ "wh": "branch-id", "name": "Branch", "qty": 10000 }]
}
```

### `item_save`

Adds an item, or changes one when `id` is an existing item. When changing, fields that are not sent stay as they are.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Item to change; empty adds a new one |
| `name` | text | new item | Name |
| `cur` | currency | new item | Currency of its prices and cost. Cannot change while there is stock |
| `price` | amount | new item | Retail price of one unit |
| `price2` | amount | no | Semi-wholesale price (tier 2) |
| `price3` | amount | no | Wholesale price (tier 3) |
| `unit` | text | no | Unit name. Default `قطعة` (piece) |
| `cost` | amount | no | Unit cost of the opening quantity of a new item |
| `qty` | quantity | no | New item: opening quantity. Existing item: sets the counted quantity |
| `wh` | id | no | Warehouse for `qty`. Default `main` |
| `min_qty` | quantity | no | Low-stock level |
| `code` | text | no | Short code, unique |
| `barcode` | text | no | Barcode of one unit, unique |
| `category` | text | no | Category |
| `pack_unit` | text | with `pack_factor` | Name of the larger unit, such as a carton |
| `pack_factor` | quantity | with `pack_unit` | Units in one pack |
| `pack_barcode` | text | no | Barcode of the pack, unique |
| `pack_price` | amount | no | Price of the pack. Default: unit price × `pack_factor` |
| `expiry` | date | no | Expiry date |
| `shelf` | text | no | Shelf |
| `specs` | text | no | Description |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the item.

**Example**

```json
{
  "name": "Coffee 250 g", "cur": "USD", "price": "4.5", "cost": "3.2", "qty": "24", "category": "Drinks",
  "pack_unit": "carton", "pack_factor": "12"
}
```

```json
{ "id": "new-id" }
```

### `items_import`

Adds many items at once. A row whose code, barcode or name already exists is skipped, or updated with `update`. A bad row is reported and does not stop the others.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `rows` | list | **yes** | Objects with the fields of [`item_save`](#item_save), without `id`. `cur` defaults to `SYP` |
| `update` | boolean | no | Update existing items. Their quantity and cost are not touched, and empty cells are ignored |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{added, updated, skipped, errors}`. Each error is `{row, name, error}`; rows count from 1.

**Example**

```json
{
  "update": true,
  "rows": [
    { "name": "Rice 1 kg", "cur": "USD", "price": "1.4", "cost": "1.1", "qty": "40" },
    { "name": "Tea 400 g", "price": "3.2" },
    { "name": "Salt", "price": "abc" }
  ]
}
```

```json
{
  "added": 1, "updated": 1, "skipped": 0,
  "errors": [{ "row": 3, "name": "Salt", "error": "«abc» ليس رقماً صحيحاً" }]
}
```

### `item_archive`

Hides an item from lists and sales. Its history stays.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Item. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "coffee-id" }
```

```json
{ "id": "new-id" }
```

### `item_card`

Stock card: every movement of an item in a period, with the balance after each.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Item |
| `wh` | id | no | One warehouse. Default: all together |
| `from` | date | no | First day of the period. Default: from the beginning |
| `to` | date | no | Last day of the period, included. Default: no end |

- **Returns:** `{item, open, rows, in, out, balance}`: opening quantity, movements (`at`, `kind`, `note`, `qty`, `by`, `wh`, `cost`, `ucost`, `balance`, and `ref`, the operation), total in, total out and final quantity. At most 5000 rows.

**Example**

```json
{ "id": "tea-id", "from": "2026-12-01" }
```

```json
{
  "item": {
    "id": "tea-id", "name": "Tea 400 g", "unit": "قطعة", "cur": "USD", "price": 300, "qty": 66000,
    "cost": 197, "cost_m": 197143, "barcode": "6291041500213", "min_qty": 5000, "archived": 0,
    "last_sale": 1798057879676, "code": "", "category": "Drinks", "pack_unit": "carton",
    "pack_factor": 12000, "pack_barcode": "", "pack_price": 0, "price2": 280, "price3": 0, "expiry": "",
    "shelf": "", "specs": ""
  },
  "open": 0,
  "rows": [
    {
      "at": 1798057879586, "kind": "stock_open", "note": "", "qty": 50000, "by": "Owner", "ref": "new-id",
      "ucost": 200000, "wh": "المستودع الرئيسي", "balance": 50000, "cost": 200
    }
  ],
  "in": 80000, "out": 14000, "balance": 66000
}
```

### `categories`

Names of the item categories in use.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** A list of names.

**Example**

```json
{}
```

```json
["Drinks"]
```

### `scan`

Finds what a scanned code means: the barcode of a unit, the barcode of a pack, an item code, or a scale barcode (13 digits starting with 20 to 29: two digits, five for the item code, five for grams, a check digit).

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `code` | text | no | Scanned text; empty returns `null` |

- **Returns:** `{item, qty, pack}`: the item, the quantity as text ready for a cart line (the weight for a scale barcode), and whether it is a pack. `null` when nothing matches.

**Example**

```json
{ "code": "6291041500213" }
```

```json
{
  "item": {
    "id": "tea-id", "name": "Tea 400 g", "unit": "قطعة", "cur": "USD", "price": 300, "qty": 66000,
    "cost": 197, "cost_m": 197143, "barcode": "6291041500213", "min_qty": 5000, "archived": 0,
    "last_sale": 1798057879676, "code": "", "category": "Drinks", "pack_unit": "carton",
    "pack_factor": 12000, "pack_barcode": "", "pack_price": 0, "price2": 280, "price3": 0, "expiry": "",
    "shelf": "", "specs": ""
  },
  "qty": "1", "pack": false
}
```

### `barcode_new`

Suggests an unused EAN‑13 barcode that starts with 629. Nothing is saved.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** `{code}`.

**Example**

```json
{}
```

```json
{ "code": "6297744310838" }
```

### `price_change`

Changes all prices, or those of one category, by a percentage.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `pct` | amount | **yes** | Percent from -90 to 1000, not zero. `%` at the end is allowed |
| `category` | text | no | Only this category. Default: every item |
| `cost` | boolean | no | Change the recorded cost too |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "pct": "10", "category": "Drinks" }
```

```json
{ "id": "new-id" }
```

### `stock_add`

Adds to the quantity of an item, or takes from it with a negative number. The value goes to the stock adjustment account, or to opening balances when `cost` is sent.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `item` | id | **yes** | Item |
| `qty` | quantity | **yes** | Not zero; negative takes out |
| `cost` | amount | no | Unit cost. Marks the quantity as an opening balance |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "item": "tea-id", "qty": "-1", "note": "Damaged" }
```

```json
{ "id": "new-id" }
```

### `stock_set`

Sets the counted quantity of one item in one warehouse and records the difference.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `item` | id | **yes** | Item |
| `qty` | quantity | **yes** | Counted quantity, zero or more |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "item": "tea-id", "qty": "45" }
```

```json
{ "id": "new-id" }
```

### `write_off`

Takes the whole quantity of an item out of every warehouse, for example after it expires.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `item` | id | **yes** | Item. An unknown id changes nothing |
| `note` | text | no | Reason. Default: `إتلاف: منتهي الصلاحية` (expired) |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** An empty object.

**Example**

```json
{ "item": "tea-id" }
```

```json
{}
```

### `stocktake`

Records a stock count of several items in one warehouse. Items that are not listed are not changed.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `lines` | list | **yes** | `{item, qty}`: item id and counted quantity. An item may appear once |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "lines": [{ "item": "tea-id", "qty": "44" }, { "item": "sugar-id", "qty": "97.5" }], "note": "Year end" }
```

```json
{ "id": "new-id" }
```

## Warehouses and transfers

### `warehouses`

Warehouses, the main one first.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** A list of `{id, name, branch}`. For the manager also `items` (items in stock) and `costs` (stock value per currency).

**Example**

```json
{}
```

```json
[
  {
    "id": "main", "name": "المستودع الرئيسي", "branch": "", "items": 3,
    "costs": { "SYP": 107800000, "USD": 11400 }
  }
]
```

### `warehouse_save`

Adds a warehouse, or changes one when `id` exists. A change saves both fields as sent.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Warehouse to change; empty adds a new one |
| `name` | text | **yes** | Name |
| `branch` | text | no | Branch it belongs to |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the warehouse.

**Example**

```json
{ "name": "Back room", "branch": "Main street" }
```

```json
{ "id": "new-id" }
```

### `warehouse_delete`

Deletes an empty warehouse. `main` cannot be deleted.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Warehouse with no quantities. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "empty-wh-id" }
```

```json
{ "id": "new-id" }
```

### `stock_transfer`

Moves one item between two warehouses. The available quantity is not checked; [`stock_move`](#stock_move) does check it.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `item` | id | **yes** | Item. The id is not checked |
| `from` | id | **yes** | Source warehouse |
| `to` | id | **yes** | Target warehouse, different from the source |
| `qty` | quantity | **yes** | Greater than zero |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "item": "tea-id", "from": "main", "to": "branch-id", "qty": "5" }
```

```json
{ "id": "new-id" }
```

### `stock_move`

Moves several items between two warehouses in one numbered document.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `from` | id | **yes** | Source warehouse; it must hold enough of each item |
| `to` | id | **yes** | Target warehouse, different from the source |
| `lines` | list | **yes** | `{item, qty}`. An item may appear once |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "from": "main", "to": "branch-id", "lines": [{ "item": "sugar-id", "qty": "20" }] }
```

```json
{ "id": "new-id" }
```

### `transfers`

The last 500 transfer documents, newest first.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, no, at, by, src, dst, lines, note, voided}`; `src` and `dst` are warehouse names. At most 500, newest first.

**Example**

```json
{}
```

```json
[
  {
    "id": "move-id", "no": 1, "at": 1798057879681, "by": "Owner", "src": "المستودع الرئيسي", "dst": "Branch",
    "lines": [{ "item": "tea-id", "name": "Tea 400 g", "qty": 10000 }], "note": "For the branch",
    "voided": false
  }
]
```

## Production

### `recipes`

Production recipes, with what one product costs now from its parts.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, item, name, unit, cur, price, qty, parts, note, cost}`. Each part is `{item, qty, name, unit, have}`; `have` is the quantity in stock. `cost` is for one unit.

**Example**

```json
{}
```

```json
[
  {
    "id": "recipe-id", "item": "basket-id", "name": "Gift basket", "unit": "قطعة", "cur": "USD",
    "price": 1200, "qty": 1000,
    "parts": [{ "item": "tea-id", "qty": 2000, "name": "Tea 400 g", "unit": "قطعة", "have": 66000 }],
    "note": "", "cost": 479
  }
]
```

### `recipe_save`

Adds a recipe, or changes one when `id` exists. A change replaces the whole recipe.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Recipe to change; empty adds a new one |
| `item` | id | **yes** | Product |
| `qty` | quantity | no | Quantity of the product that the parts make. Default 1 |
| `lines` | list | **yes** | Parts: `{item, qty}`. The product cannot be one of them |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recipe.

**Example**

```json
{
  "item": "basket-id", "qty": "1",
  "lines": [{ "item": "tea-id", "qty": "2" }, { "item": "sugar-id", "qty": "1" }]
}
```

```json
{ "id": "new-id" }
```

### `recipe_archive`

Hides a recipe.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Recipe. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "recipe-id" }
```

```json
{ "id": "new-id" }
```

### `assemble`

Makes a quantity of a product from its recipe: the parts leave the stock and the product enters it at their cost. `reverse` takes products apart again.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `recipe` | id | **yes** | Recipe |
| `qty` | quantity | **yes** | Quantity of the product, greater than zero. The stock must be enough |
| `reverse` | boolean | no | Take the product apart |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "recipe": "recipe-id", "qty": "3" }
```

```json
{ "id": "new-id" }
```

### `productions`

The last 500 production documents, newest first.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, no, at, by, item, name, unit, cur, qty, reverse, parts, cost, note, voided, wh}`; `cost` is for the whole quantity. At most 500, newest first.

**Example**

```json
{}
```

```json
[
  {
    "id": "new-id", "no": 1, "at": 1798057881799, "by": "Owner", "item": "basket-id", "name": "Gift basket",
    "unit": "قطعة", "cur": "USD", "qty": 3000, "reverse": false,
    "parts": [{ "item": "tea-id", "name": "Tea 400 g", "qty": 6000 }], "cost": 1437, "note": "",
    "voided": false, "wh": "المستودع الرئيسي"
  }
]
```

## Customers and vendors

### `customers`

Customers and vendors with their balances; those with a balance come first. With `staff_view` = `nodebt`, employees get empty balances.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `q` | text | no | Search words (name, phone) |
| `kind` | text | no | `customer` or `vendor`; parties saved as `both` are in either list. Default: all |

- **Returns:** `{list, total, pay}`. Each party has `id`, `name`, `phone`, `kind`, `address`, `note`, `grp` group, `lim` and `lim_cur` debt limit, `tier`, `rep`, `acc_cur`, `total` (what the party owes) and `pay` (what the shop owes the party), both per currency. The outer `total` and `pay` add up the whole shop.

**Example**

```json
{ "kind": "customer" }
```

```json
{
  "list": [
    {
      "id": "ali-id", "name": "Ali", "phone": "0900000001", "kind": "customer", "address": "", "grp": "",
      "lim": 0, "lim_cur": "", "tier": 1, "rep": "", "acc_cur": "", "note": "", "total": { "USD": 500 },
      "pay": {}
    }
  ],
  "total": { "USD": 3500 }, "pay": { "USD": 3800 }
}
```

### `customer`

Account statement of one customer or vendor. Refused to employees when `staff_view` is `nodebt`.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Party |
| `from` | date | no | First day of the period. Default: from the beginning |
| `to` | date | no | Last day of the period, included. Default: no end |

- **Returns:** The party (`grp` group, `lim` and `lim_cur` debt limit, `tier`, `rep`, `acc_cur`, `total` (what the party owes) and `pay` (what the shop owes the party), both per currency), with `open` (balance before `from`), `entries` (newest first, at most 2000), `installments` (plans as in [`installments`](#installments)) and `shop`. In an entry, a positive `amount` means the party owes more, `side` is `r` (receivable) or `p` (payable), and `voided` is 0 or 1.

**Example**

```json
{ "id": "ali-id", "from": "2026-12-01" }
```

```json
{
  "id": "ali-id", "name": "Ali", "phone": "0900000001", "kind": "customer", "archived": 0, "address": "",
  "grp": "", "lim": 0, "lim_cur": "", "tier": 1, "rep": "", "acc_cur": "", "note": "",
  "total": { "USD": 500 }, "pay": {},
  "entries": [
    {
      "id": "new-id", "ref": "new-id", "kind": "check_in", "no": null, "cur": "USD", "amount": -400,
      "side": "r", "at": 1798057879684, "note": "شيك 100200 · City Bank", "by": "Owner", "voided": 0
    }
  ],
  "open": {}, "installments": [],
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" }
}
```

### `customer_save`

Adds a customer or vendor. With `id` it changes one, and fields that are not sent stay as they are.

- **Permission:** Any user. `id` and `open` are for the manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Party to change |
| `name` | text | new party | Name |
| `phone` | text | no | Phone |
| `kind` | text | no | `customer` (default), `vendor` or `both` |
| `address` | text | no | Address |
| `group` | text | no | Group |
| `limit` | amount | no | Debt limit; 0 means none |
| `limit_cur` | currency | no | Currency of the limit. Default `SYP` |
| `tier` | whole number | no | Price tier: 1 retail (default), 2 semi-wholesale, 3 wholesale |
| `rep` | id | no | Sales representative (a staff id) |
| `acc_cur` | currency | no | Currency in which new debts are recorded, whatever the invoice currency. Empty: each debt in its own currency |
| `acc_conv` | boolean | no | With an existing party and `acc_cur`: also convert the current balance at today’s rate |
| `note` | text | no | Free note |
| `open` | sums | no | New party only: balance before the program, owed by a customer or owed to a vendor |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the party.

**Example**

```json
{
  "name": "Huda", "phone": "0900000009", "tier": "2", "limit": "500", "limit_cur": "USD",
  "open": { "USD": "25" }
}
```

```json
{ "id": "new-id" }
```

### `customer_archive`

Hides a customer or vendor whose balance is zero.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Party. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "huda-id" }
```

```json
{ "id": "new-id" }
```

## Sales and purchases

### `sale_calc`

Calculates a cart without saving it. Saving uses the same function, so what is shown is what is recorded.

- **Permission:** Any user. A discount needs the `discount` permission.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `buy` | boolean | no | Purchase instead of sale (default `price` is the cost) |
| `lines` | list | no | `{item, qty, price, disc, pack, note}`. `item` and `qty` are required. `pack: true` means `qty` counts packs. `price` defaults to the item's price for the customer's tier; sending it needs the `price` permission, otherwise it is ignored. `disc` is an amount or a percent such as `5%`. An empty cart gives zeros |
| `cur` | currency | no | Invoice currency: every price and amount is in it, and items in other currencies are converted. Default: each item in its own currency |
| `rate` | decimal | no | Exchange rate for this document: units of `cur` (or pounds, when `cur` is empty or `USD`) for one dollar. Default: the shop’s rate |
| `customer` | id | no | Customer; `vendor` is the same field |
| `tier` | JSON number | no | Price tier 1 to 3 for this cart. Needs the `price` permission, otherwise ignored |
| `disc` | text | no | Discount on the whole document: an amount or a percent such as `5%` |
| `disc_cur` | currency | no | Currency of `disc`. Default: `cur`, otherwise the main currency of the lines |
| `tax_pct` | amount | no | Tax percent, 0 to 100, after the discount |
| `ship` | amount | no | Delivery fee added to the total |
| `ship_cur` | currency | no | Currency of `ship`. Default as for `disc_cur` |
| `debt` | boolean | no | Put what is not paid now on the customer's account. Default `false`: all paid in cash. `debt` and `credit` are the same field |
| `paid` | amount | no | With `debt`: the part paid now |
| `pay_cur` | currency | no | Currency of the money paid. Default: `cur`, otherwise each currency on its own |
| `credit_cur` | currency | no | Currency in which the debt is recorded; `-` keeps each currency. Default: the party's `acc_cur`, then `cur` |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Returns:** `{lines, sub, disc, tax, ship, total, all, bill, credit, balance, limit, rate}`. `total` is per currency, `all` is the whole total in each currency of the shop, `bill` is the invoice in its own currency when `cur` is sent, `credit` is what stays on the account, `balance` is the balance now, and `limit` is a warning text when the debt limit is passed.

**Example**

```json
{ "customer": "ali-id", "debt": true, "disc": "5%", "lines": [{ "item": "tea-id", "qty": "4" }] }
```

```json
{
  "lines": [{ "price": 300, "cur": "USD", "disc": 0, "total": 1200, "qty": 4000, "bill": null }],
  "sub": { "USD": 1200 }, "disc": { "USD": 60 }, "tax": {}, "ship": {}, "total": { "USD": 1140 },
  "all": { "SYP": 14820000, "TRY": 49191, "USD": 1140 }, "bill": null, "credit": { "USD": 1140 },
  "balance": { "total": { "USD": 500 }, "pay": {} }, "limit": null, "rate": 1300000
}
```

### `sale`

Records a sale, or replaces one (`replaces`). Goods leave the stock at average cost and the money enters the cash box or the customer's account.

- **Permission:** Any user. A discount needs `discount`, a typed price needs `price` (otherwise the item’s price is used), and `replaces` needs `edit`. An employee cannot exceed the customer’s debt limit; the manager gets a [warning](#warnings-and-force) first, as for selling more than the stock or below cost.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `lines` | list | **yes** | `{item, qty, price, disc, pack, note}`. `item` and `qty` are required. `pack: true` means `qty` counts packs. `price` defaults to the item's price for the customer's tier; sending it needs the `price` permission, otherwise it is ignored. `disc` is an amount or a percent such as `5%` |
| `cur` | currency | no | Invoice currency: every price and amount is in it, and items in other currencies are converted. Default: each item in its own currency |
| `rate` | decimal | no | Exchange rate for this document: units of `cur` (or pounds, when `cur` is empty or `USD`) for one dollar. Default: the shop’s rate |
| `customer` | id | with `debt` | Customer |
| `new_customer` | object | no | When `customer` is empty: `{name, phone, address}` of a new customer to add with the document |
| `tier` | JSON number | no | Price tier 1 to 3 for this sale. Needs the `price` permission, otherwise ignored |
| `disc` | text | no | Discount on the whole document: an amount or a percent such as `5%` |
| `disc_cur` | currency | no | Currency of `disc`. Default: `cur`, otherwise the main currency of the lines |
| `tax_pct` | amount | no | Tax percent, 0 to 100, after the discount |
| `ship` | amount | no | Delivery fee added to the total |
| `ship_cur` | currency | no | Currency of `ship`. Default as for `disc_cur` |
| `debt` | boolean | no | Put what is not paid now on the customer's account. Default `false`: all paid in cash. `debt` and `credit` are the same field |
| `paid` | amount | no | With `debt`: the part paid now |
| `pay_cur` | currency | no | Currency of the money paid. Default: `cur`, otherwise each currency on its own |
| `credit_cur` | currency | no | Currency in which the debt is recorded; `-` keeps each currency. Default: the party's `acc_cur`, then `cur` |
| `inst` | object | no | Pay the rest in installments: `{count, every, first_due}`. `count` is required (1 to 120); `every` is days between them, 0 or empty for a month; `first_due` is a date |
| `rep` | id | no | Sales representative (a staff id). Default: the customer's |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |
| `quote` | id | no | Quote this sale comes from; the quote becomes `done` |
| `replaces` | id | no | Sale to void and replace with this one. It keeps the old date unless `date` is sent |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** The saved document, as in [`doc_get`](#doc_get).

**Example**

```json
{
  "customer": "ali-id", "debt": true, "paid": "5", "pay_cur": "USD", "disc": "5%",
  "lines": [{ "item": "tea-id", "qty": "4" }]
}
```

```json
{
  "id": "new-id", "no": 3, "at": 1798057882050, "by": "Owner", "who": "owner-device-id", "rep": null,
  "customer": "ali-id", "customer_name": "Ali", "customer_phone": "0900000001", "customer_address": "",
  "debt": true, "total": { "USD": 1140 }, "paid": { "USD": 500 }, "voided": false,
  "lines": [
    {
      "item": "tea-id", "name": "Tea 400 g", "qty": 4000, "price": 300, "cur": "USD", "packs": 0, "unit": "",
      "disc": 0, "note": "", "bill": null, "total": 1200, "net": 1140, "cost": 197, "cv": 789
    }
  ],
  "terms": {
    "disc": { "USD": 60 }, "tax": {}, "tax_pct": 0, "ship": {},
    "pay": [{ "cur": "USD", "amount": 500, "for_cur": "USD", "for_amount": 500 }], "rate": 1300000,
    "note": "", "rep": null, "quote": null, "replaces": null
  },
  "cash": null, "wh": "main", "doc": "sale", "bill_paid": null,
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" },
  "returns": [], "plans": [], "wh_name": "المستودع الرئيسي",
  "balance": { "total": { "USD": 1140 }, "pay": {} }
}
```

### `purchase`

Records a purchase, or replaces one (`replaces`). Goods enter the stock and the average cost is recalculated.

- **Permission:** `purchase`. `replaces` is for the manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `lines` | list | **yes** | `{item, qty, price, disc, pack, note}`. `item` and `qty` are required. `pack: true` means `qty` counts packs. `price` defaults to the item's last cost. `disc` is an amount or a percent such as `5%` |
| `cur` | currency | no | Invoice currency: every price and amount is in it, and items in other currencies are converted. Default: each item in its own currency |
| `rate` | decimal | no | Exchange rate for this document: units of `cur` (or pounds, when `cur` is empty or `USD`) for one dollar. Default: the shop’s rate |
| `vendor` | id | with `credit` | Vendor |
| `new_customer` | object | no | When `vendor` is empty: `{name, phone, address}` of a new vendor to add with the document |
| `disc` | text | no | Discount on the whole document: an amount or a percent such as `5%` |
| `disc_cur` | currency | no | Currency of `disc`. Default: `cur`, otherwise the main currency of the lines |
| `tax_pct` | amount | no | Tax percent, 0 to 100, after the discount |
| `ship` | amount | no | Delivery fee added to the total |
| `ship_cur` | currency | no | Currency of `ship`. Default as for `disc_cur` |
| `credit` | boolean | no | Put what is not paid now on the vendor's account. Default `false`: all paid in cash. `debt` and `credit` are the same field |
| `paid` | amount | no | With `credit`: the part paid now |
| `pay_cur` | currency | no | Currency of the money paid. Default: `cur`, otherwise each currency on its own |
| `credit_cur` | currency | no | Currency in which the debt is recorded; `-` keeps each currency. Default: the party's `acc_cur`, then `cur` |
| `inst` | object | no | Pay the rest in installments: `{count, every, first_due}`. `count` is required (1 to 120); `every` is days between them, 0 or empty for a month; `first_due` is a date |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |
| `quote` | id | no | Purchase order this comes from; the order becomes `done` |
| `replaces` | id | no | Purchase to void and replace with this one. It keeps the old date unless `date` is sent |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the purchase.

**Example**

```json
{
  "vendor": "sham-id", "credit": true, "paid": "10",
  "lines": [{ "item": "tea-id", "qty": "12", "price": "1.9" }]
}
```

```json
{ "id": "new-id" }
```

### `sale_return`

Returns goods from a sale, at the prices of the sale.

- **Permission:** `return`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | The sale |
| `lines` | list | **yes** | `{item, qty, idx}`. `item` and `qty` are required; `idx` is the line's position in the document, from 0, for when an item is on several lines. A quantity above what is left is reduced to it |
| `refund` | text | no | `cash`: money goes through a cash box; `credit`: through the account. Default: as in the original document |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the return.

**Example**

```json
{ "id": "sale-id", "lines": [{ "item": "tea-id", "qty": "1" }] }
```

```json
{ "id": "new-id" }
```

### `purchase_return`

Returns goods to the vendor, from a purchase.

- **Permission:** `purchase`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | The purchase |
| `lines` | list | **yes** | `{item, qty, idx}`. `item` and `qty` are required; `idx` is the line's position in the document, from 0, for when an item is on several lines. A quantity above what is left is reduced to it |
| `refund` | text | no | `cash`: money goes through a cash box; `credit`: through the account. Default: as in the original document |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the return.

**Example**

```json
{ "id": "purchase-id", "lines": [{ "item": "tea-id", "qty": "2" }] }
```

```json
{ "id": "new-id" }
```

### `free_return`

A return without the original document: from a customer, or to a vendor.

- **Permission:** `return` for a return from a customer, `purchase` for a return to a vendor.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `sale` | boolean | no | `true` (default): from a customer. `false`: to a vendor |
| `lines` | list | **yes** | `{item, qty, price, disc, pack, note}`. `item` and `qty` are required. `pack: true` means `qty` counts packs. `price` defaults to the item's price for the customer's tier; sending it needs the `price` permission, otherwise it is ignored. `disc` is an amount or a percent such as `5%` |
| `cur` | currency | no | Invoice currency: every price and amount is in it, and items in other currencies are converted. Default: each item in its own currency |
| `rate` | decimal | no | Exchange rate for this document: units of `cur` (or pounds, when `cur` is empty or `USD`) for one dollar. Default: the shop’s rate |
| `customer` | id | with `debt` | Customer or vendor; `vendor` is the same field |
| `tier` | JSON number | no | Price tier 1 to 3. Needs the `price` permission, otherwise ignored |
| `disc` | text | no | Discount on the whole document: an amount or a percent such as `5%` |
| `disc_cur` | currency | no | Currency of `disc`. Default: `cur`, otherwise the main currency of the lines |
| `tax_pct` | amount | no | Tax percent, 0 to 100, after the discount |
| `ship` | amount | no | Delivery fee added to the total |
| `ship_cur` | currency | no | Currency of `ship`. Default as for `disc_cur` |
| `debt` | boolean | no | Put what is not paid now on the party's account. Default `false`: all paid in cash. `debt` and `credit` are the same field |
| `paid` | amount | no | With `debt`: the part paid now |
| `pay_cur` | currency | no | Currency of the money paid. Default: `cur`, otherwise each currency on its own |
| `credit_cur` | currency | no | Currency in which the debt is recorded; `-` keeps each currency. Default: the party's `acc_cur`, then `cur` |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `wh` | id | no | Warehouse. Default: the user's own warehouse, otherwise `main` |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** The saved document, as in [`doc_get`](#doc_get).

**Example**

```json
{ "customer": "ali-id", "debt": true, "lines": [{ "item": "tea-id", "qty": "1" }] }
```

```json
{
  "id": "new-id", "no": 1, "side": "sale", "ref": "", "at": 1798057882132, "by": "Owner",
  "who": "owner-device-id", "customer": "ali-id", "customer_name": "Ali", "customer_phone": "0900000001",
  "customer_address": "", "debt": true, "total": { "USD": 300 }, "taxes": {}, "voided": false,
  "lines": [
    {
      "item": "tea-id", "name": "Tea 400 g", "qty": 1000, "price": 300, "cur": "USD", "packs": 0, "unit": "",
      "disc": 0, "note": "", "bill": null, "total": 300, "net": 300, "cost": 197, "cv": 197
    }
  ],
  "terms": {
    "disc": {}, "tax": {}, "tax_pct": 0, "ship": {}, "pay": [], "rate": 1300000, "note": "", "rep": null,
    "quote": null, "replaces": null
  },
  "wh": "main", "ref_no": null, "doc": "return", "bill_paid": null,
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" },
  "returns": [], "plans": [], "wh_name": "المستودع الرئيسي",
  "balance": { "total": { "USD": 200 }, "pay": {} }
}
```

### `sales`

Latest sales, newest first. Employees without `reports` get only their own.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `limit` | JSON number | no | Most rows to return, 1 to 5000. Default 100 |

- **Returns:** A list of sales: `id`, `no`, `at`, `by`, `customer`, `customer_name`, `debt`, `total`, `paid`, `voided`, `lines`, `terms`, `cash`, `wh` and `returns` (their number). `lines` and `terms` are described in [`doc_get`](#doc_get).

**Example**

```json
{ "limit": 20 }
```

```json
[
  {
    "id": "cash-sale-id", "no": 2, "at": 1798057879679, "by": "Owner", "customer": null,
    "customer_name": null, "debt": false, "total": { "SYP": 2800000 }, "paid": { "SYP": 2800000 },
    "voided": false,
    "lines": [
      {
        "item": "sugar-id", "name": "Sugar 1 kg", "qty": 2000, "price": 1400000, "cur": "SYP", "packs": 0,
        "unit": "", "disc": 0, "note": "", "bill": null, "total": 2800000, "net": 2800000, "cost": 1100000,
        "cv": 2200000
      }
    ],
    "terms": {
      "disc": {}, "tax": {}, "tax_pct": 0, "ship": {}, "pay": [], "rate": 1300000, "note": "", "rep": null,
      "quote": null, "replaces": null
    },
    "cash": null, "wh": "main", "returns": 0
  }
]
```

### `purchases`

Latest purchases, newest first.

- **Permission:** `purchase`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `limit` | JSON number | no | Most rows to return, 1 to 5000. Default 100 |

- **Returns:** The same as [`sales`](#sales), with `vendor`, `vendor_name`, `credit` and `note` in place of `customer`, `customer_name` and `debt`.

**Example**

```json
{ "limit": 20 }
```

```json
[
  {
    "id": "purchase-id", "no": 1, "at": 1798057879674, "by": "Owner", "vendor": "sham-id",
    "vendor_name": "Sham supplies", "credit": true, "total": { "USD": 3800 }, "paid": {}, "voided": false,
    "lines": [
      {
        "item": "tea-id", "name": "Tea 400 g", "qty": 20000, "price": 190, "cur": "USD", "packs": 0,
        "unit": "", "disc": 0, "note": "", "bill": null, "total": 3800, "net": 3800, "cost": 190, "cv": 3800
      }
    ],
    "terms": {
      "disc": {}, "tax": {}, "tax_pct": 0, "ship": {}, "pay": [], "rate": 1300000, "note": "", "rep": null,
      "quote": null, "replaces": null
    },
    "cash": null, "wh": "main", "note": "", "returns": 0
  }
]
```

### `sale_get`

One sale; the same as [`doc_get`](#doc_get) with `doc` = `sale`.

- **Permission:** Any user. Employees open only sales they made, unless they have `reports`, `return`, `edit` or `delete`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Sale |

- **Returns:** The saved document, as in [`doc_get`](#doc_get).

**Example** (reply shortened to the fields that matter here)

```json
{ "id": "sale-id" }
```

```json
{ "doc": "sale", "id": "sale-id", "no": 1, "customer_name": "Ali", "total": { "USD": 1200 } }
```

### `purchase_get`

One purchase; the same as [`doc_get`](#doc_get) with `doc` = `purchase`.

- **Permission:** `purchase`. Employees open only purchases they made, unless they have `reports`, `return`, `edit` or `delete`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Purchase |

- **Returns:** The saved document, as in [`doc_get`](#doc_get).

**Example** (reply shortened to the fields that matter here)

```json
{ "id": "purchase-id" }
```

```json
{
  "doc": "purchase", "id": "purchase-id", "no": 1, "vendor_name": "Sham supplies", "total": { "USD": 3800 }
}
```

### `doc_get`

A whole document, ready to show or print.

- **Permission:** Any user. `purchase` needs the `purchase` permission. Except for quotes, employees open only documents they made, unless they have `reports`, `return`, `edit` or `delete`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `doc` | text | **yes** | `sale`, `purchase`, `return` or `quote` |
| `id` | id | **yes** | Document |

- **Returns:** An object with:
  - `doc`, `id`, `no`, `at`, `by` and `who` (author name, and staff or device id), `voided`, `wh`, `wh_name`, `shop` (for printing).
  - The party: `customer`, `customer_name`, `customer_phone`, `customer_address`; for a purchase these start with `vendor`. `debt` (for a purchase `credit`) tells whether it is on account, and `balance` is the party’s balance now.
  - `total`, `paid`, and `bill_paid` for an invoice in one currency.
  - `lines`: `item`, `name`, `qty` (in units), `packs`, `unit`, `price`, `cur`, `disc`, `total` (after the line discount), `net` (after the whole discount too), `cost`, `cv` (cost of the line), `bill` (the line in the invoice currency) and `note`.
  - `terms`: `disc`, `tax`, `tax_pct`, `ship`, `pay` (payments: `amount` in `cur` that settled `for_amount` in `for_cur`), `rate`, `bill`, `rep`, `quote`, `replaces` and `note`.
  - `returns` and `plans`: returns from this document and its installment plans.
  - Returns also have `side` (`sale` or `purchase`), `ref` and `ref_no` (the original), and `taxes`. Quotes also have `is_order`, `valid`, `name`, `status` (`open`, `expired`, `done` or `cancelled`) and `invoice` (the document made from it).

**Example**

```json
{ "doc": "sale", "id": "sale-id" }
```

```json
{
  "id": "sale-id", "no": 1, "at": 1798057879676, "by": "Owner", "who": "owner-device-id", "rep": "sara-id",
  "customer": "ali-id", "customer_name": "Ali", "customer_phone": "0900000001", "customer_address": "",
  "debt": true, "total": { "USD": 1200 }, "paid": { "USD": 200 }, "voided": false,
  "lines": [
    {
      "item": "tea-id", "name": "Tea 400 g", "qty": 4000, "price": 300, "cur": "USD", "packs": 0, "unit": "",
      "disc": 0, "note": "", "bill": null, "total": 1200, "net": 1200, "cost": 197, "cv": 789
    }
  ],
  "terms": {
    "disc": {}, "tax": {}, "tax_pct": 0, "ship": {},
    "pay": [{ "cur": "USD", "amount": 200, "for_cur": "USD", "for_amount": 200 }], "rate": 1300000,
    "note": "", "rep": "sara-id", "quote": null, "replaces": null
  },
  "cash": null, "wh": "main", "doc": "sale", "bill_paid": null,
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" },
  "returns": [], "plans": [], "wh_name": "المستودع الرئيسي",
  "balance": { "total": { "USD": 500 }, "pay": {} }
}
```

### `invoices`

Sales, purchases and returns of a period in one list, with a summary. Voided documents are listed but not counted.

- **Permission:** Any user. Employees without `purchase` get sales when `kind` is empty; without `reports` they get only their own documents.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `kind` | text | no | `sale`, `purchase`, `sale_return` or `purchase_return`. Default: all |
| `from` | date | no | First day of the period. Default: from the beginning |
| `to` | date | no | Last day of the period, included. Default: no end |
| `q` | text | no | Search words: number, party or author |
| `limit` | JSON number | no | Most rows to return, 1 to 5000. Default 300 |

- **Returns:** `{rows, total, summary}`. A row has `doc`, `id`, `no`, `at`, `rec` (when it was recorded), `by`, `party`, `party_name`, `credit`, `total`, `paid`, `bill`, `bill_paid`, `taxes`, `costs`, `profits`, `voided`, `returns`, `ref` and `items` (number of lines). The outer `total` is the number of rows before `limit`. `summary` has `count`, `sales`, `purchases`, `credit` (unpaid) and `profits`, after returns.

**Example**

```json
{ "kind": "sale", "from": "2026-12-01" }
```

```json
{
  "rows": [
    {
      "doc": "sale", "id": "cash-sale-id", "no": 2, "at": 1798057879679, "rec": 1798057879679, "by": "Owner",
      "party": null, "party_name": null, "credit": false, "total": { "SYP": 2800000 },
      "paid": { "SYP": 2800000 }, "bill_paid": null, "taxes": {}, "costs": { "SYP": 2200000 },
      "voided": false, "returns": 0, "ref": null, "items": 1, "profits": { "SYP": 600000 }, "bill": null
    }
  ],
  "total": 2,
  "summary": {
    "count": 2, "sales": { "SYP": 2800000, "USD": 1200 }, "purchases": {}, "credit": { "USD": 1000 },
    "profits": { "SYP": 600000, "USD": 411 }
  }
}
```

### `quotes`

The last 1000 quotes and purchase orders, newest first.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** A list of quotes with the fields described under [`doc_get`](#doc_get). At most 1000.

**Example**

```json
{}
```

```json
[
  {
    "id": "quote-id", "no": 1, "is_order": false, "at": 1798057879690, "by": "Owner", "customer": "nour-id",
    "customer_name": "Nour market", "customer_phone": "", "customer_address": "", "name": "",
    "total": { "USD": 1800 },
    "lines": [
      {
        "item": "tea-id", "name": "Tea 400 g", "qty": 6000, "price": 300, "cur": "USD", "packs": 0,
        "unit": "", "disc": 0, "note": "", "bill": null, "total": 1800, "net": 1800, "cost": 0, "cv": 0
      }
    ],
    "terms": {
      "disc": {}, "tax": {}, "tax_pct": 0, "ship": {}, "pay": [], "rate": 1300000, "note": "", "rep": null,
      "quote": null, "replaces": null
    },
    "valid": 1799528400000, "cancelled": false, "invoice": null, "status": "open"
  }
]
```

### `quote_save`

Saves a price quote for a customer or a purchase order to a vendor. It changes neither stock nor accounts. Turn it into an invoice by sending its id as `quote` in [`sale`](#sale) or [`purchase`](#purchase).

- **Permission:** Any user. `order` needs `purchase`; a discount on a quote needs `discount`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Quote to change; only while it is not done or cancelled. Empty adds a new one |
| `order` | boolean | no | Purchase order instead of quote |
| `lines` | list | **yes** | `{item, qty, price, disc, pack, note}`. `item` and `qty` are required. `pack: true` means `qty` counts packs. `price` defaults to the item's price for the customer's tier; sending it needs the `price` permission, otherwise it is ignored. `disc` is an amount or a percent such as `5%` |
| `cur` | currency | no | Invoice currency: every price and amount is in it, and items in other currencies are converted. Default: each item in its own currency |
| `rate` | decimal | no | Exchange rate for this document: units of `cur` (or pounds, when `cur` is empty or `USD`) for one dollar. Default: the shop’s rate |
| `customer` | id | no | Customer or vendor; `vendor` is the same field |
| `name` | text | no | Name to print when no party is chosen |
| `valid` | date | no | Valid until |
| `tier` | JSON number | no | Price tier 1 to 3. Needs the `price` permission, otherwise ignored |
| `disc` | text | no | Discount on the whole document: an amount or a percent such as `5%` |
| `disc_cur` | currency | no | Currency of `disc`. Default: `cur`, otherwise the main currency of the lines |
| `tax_pct` | amount | no | Tax percent, 0 to 100, after the discount |
| `ship` | amount | no | Delivery fee added to the total |
| `ship_cur` | currency | no | Currency of `ship`. Default as for `disc_cur` |
| `rep` | id | no | Sales representative (a staff id). Default: the customer's |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** The saved document, as in [`doc_get`](#doc_get).

**Example** (reply shortened to the fields that matter here)

```json
{ "customer": "nour-id", "valid": "2027-01-15", "lines": [{ "item": "tea-id", "qty": "10" }] }
```

```json
{
  "doc": "quote", "id": "new-id", "no": 2, "is_order": false, "customer_name": "Nour market",
  "total": { "USD": 3000 }, "valid": 1799960400000, "status": "open",
  "lines": [
    {
      "item": "tea-id", "name": "Tea 400 g", "qty": 10000, "price": 300, "cur": "USD", "packs": 0,
      "unit": "", "disc": 0, "note": "", "bill": null, "total": 3000, "net": 3000, "cost": 0, "cv": 0
    }
  ]
}
```

### `quote_cancel`

Cancels an open or expired quote or order.

- **Permission:** Any user. An employee can cancel purchase orders too.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Quote |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "quote-id" }
```

```json
{ "id": "new-id" }
```

## Money

### `payment`

Money received from a customer. `back` records money given back to the customer.

- **Permission:** Any user. `back` is for the manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `customer` | id | **yes** | Customer |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `for_cur` | currency | no | Currency of the debt being settled, when it differs from `cur`; `-` means the same. Default: the same currency if there is a debt in it, otherwise the party's `acc_cur` |
| `for_amount` | amount | no | How much of the debt it settles, in `for_cur`. Default: `amount` at the exchange rate |
| `rate` | amount | no | Pounds for one dollar, for this payment only |
| `back` | boolean | no | Pay the customer back |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force) (with `back`).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "customer": "ali-id", "cur": "USD", "amount": "3" }
```

```json
{ "id": "new-id" }
```

### `vendor_payment`

Money paid to a vendor. `back` records money the vendor gives back.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `customer` | id | **yes** | Vendor. The field is named `customer` here too |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `for_cur` | currency | no | Currency of the debt being settled, when it differs from `cur`; `-` means the same. Default: the same currency if there is a debt in it, otherwise the party's `acc_cur` |
| `for_amount` | amount | no | How much of the debt it settles, in `for_cur`. Default: `amount` at the exchange rate |
| `rate` | amount | no | Pounds for one dollar, for this payment only |
| `back` | boolean | no | The vendor pays back |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "customer": "sham-id", "cur": "SYP", "amount": "130000", "for_cur": "USD" }
```

```json
{ "id": "new-id" }
```

### `debt`

Adds a debt to a customer without an invoice, against opening balances.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `customer` | id | **yes** | Customer |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `credit_cur` | currency | no | Currency in which the debt is recorded, at today's rate; `-` keeps `cur`. Default: the party's `acc_cur` |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "customer": "ali-id", "cur": "USD", "amount": "12", "note": "From the old book" }
```

```json
{ "id": "new-id" }
```

### `vendor_debt`

Adds a debt of the shop to a vendor without an invoice, against opening balances.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `customer` | id | **yes** | Vendor. The field is named `customer` here too |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `credit_cur` | currency | no | Currency in which the debt is recorded, at today's rate; `-` keeps `cur`. Default: the party's `acc_cur` |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "customer": "sham-id", "cur": "USD", "amount": "40" }
```

```json
{ "id": "new-id" }
```

### `expense`

Pays an expense from a cash box.

- **Permission:** `expense`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `account` | id | **yes** | Expense account from [`accounts`](#accounts) |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "account": "5103", "cur": "USD", "amount": "10", "note": "Rent" }
```

```json
{ "id": "new-id" }
```

### `income`

Receives other income into a cash box.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `account` | id | **yes** | Income account from [`accounts`](#accounts) |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "account": "4103", "cur": "USD", "amount": "7" }
```

```json
{ "id": "new-id" }
```

### `box_add`

Puts money into a cash box as capital or as an opening balance.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `box` | id | **yes** | Cash box from [`boxes`](#boxes) |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `source` | text | no | `opening`: against opening balances. Anything else: against capital |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "box": "1102", "cur": "USD", "amount": "100", "source": "opening" }
```

```json
{ "id": "new-id" }
```

### `box_take`

Takes money out of a cash box, against capital or opening balances.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `box` | id | **yes** | Cash box from [`boxes`](#boxes) |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `source` | text | no | `opening`: against opening balances. Anything else: against capital |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "box": "1102", "cur": "USD", "amount": "50" }
```

```json
{ "id": "new-id" }
```

### `box_close`

Closes a cash box. If money is left in it, the money moves first.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Cash box |
| `to` | id | if the box is not empty | Another box for the rest, or `3101` (capital) |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "1104", "to": "1102" }
```

```json
{ "id": "new-id" }
```

### `transfer`

Moves money between two cash boxes.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `from` | id | **yes** | Source box |
| `to` | id | **yes** | Target box, different from the source |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "from": "1102", "to": "1104", "cur": "USD", "amount": "20" }
```

```json
{ "id": "new-id" }
```

### `exchange`

Changes money from one currency to another.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `from_cur` | currency | **yes** | Currency given |
| `from_amount` | amount | **yes** | Amount given |
| `to_cur` | currency | **yes** | Currency received, different from `from_cur` |
| `to_amount` | amount | **yes** | Amount received |
| `from` | id | no | Source box. Default: the box of `from_cur` |
| `to` | id | no | Target box. Default: the box of `to_cur` |
| `note` | text | no | Free note |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "from_cur": "USD", "from_amount": "50", "to_cur": "SYP", "to_amount": "650000" }
```

```json
{ "id": "new-id" }
```

### `journal_add`

Records a journal entry by hand.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `memo` | text | **yes** | Description |
| `lines` | list | **yes** | At least two of `{account, cur, debit, credit, party}`. `account` and `cur` are required, with `debit` or `credit`. `party` is required for accounts `1110` and `2101` (customer or vendor id) and `1130` (staff id). Debits must equal credits in each currency |
| `replaces` | id | no | Voucher to void and replace with this one, in one step (an edit). The new voucher keeps the old date unless `date` is sent. Manager only |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{
  "memo": "Owner adds a laptop",
  "lines": [
    { "account": "1102", "cur": "USD", "debit": "200" },
    { "account": "3101", "cur": "USD", "credit": "200" }
  ]
}
```

```json
{ "id": "new-id" }
```

### `vouchers`

Money documents of a period: payments, expenses, transfers, cheques, journal entries and so on; invoices and stock movements are not included. At most 2000.

- **Permission:** Any user. Employees without `reports` get only their own.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `from` | date | no | First day. Default: start of this month |
| `to` | date | no | Last day of the period, included. Default: no end |
| `q` | text | no | Search words: number, party, description, author, box or account |

- **Returns:** A list of `{id, no, at, kind, memo, by, voided, party, party_name, box, account, total}`. `box` and `account` are names, and `total` is the change in the cash boxes: negative when money goes out. At most 2000, newest first.

**Example**

```json
{ "from": "2026-12-01" }
```

```json
[
  {
    "id": "new-id", "no": null, "at": 1798057879687, "kind": "asset_buy", "memo": "شراء أصل: Fridge",
    "by": "Owner", "voided": false, "party_name": null, "party": null, "box": "الصندوق - دولار",
    "account": "الأصول الثابتة (التكلفة)", "total": { "USD": -30000 }
  }
]
```

### `voucher_get`

One money document with its journal lines, ready to print.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Voucher |

- **Returns:** The voucher, as in [`vouchers`](#vouchers), with `lines` (`account`, `name`, `cur`, `amount`, `party`, `party_name`; debit is positive), `balance` of the party, `op` (the operation as recorded, for the manager only) and `shop`.

**Example**

```json
{ "id": "payment-id" }
```

```json
{
  "id": "payment-id", "no": 3, "at": 1798057879682, "kind": "payment", "memo": "Part of the debt",
  "by": "Owner", "voided": false, "party_name": "Ali", "party": "ali-id", "box": "الصندوق - دولار",
  "account": "ذمم الزبائن", "total": { "USD": 100 },
  "lines": [
    {
      "account": "1102", "name": "الصندوق - دولار", "cur": "USD", "amount": 100, "party": null,
      "party_name": null
    }
  ],
  "balance": { "total": { "USD": 500 }, "pay": {} },
  "op": {
    "t": "payment", "customer": "ali-id", "cur": "USD", "amount": 100, "note": "Part of the debt",
    "cash": null
  },
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" }
}
```

### `accounts`

Chart of accounts with balances. Debit is positive, credit is negative.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, name, kind, parent, is_box, bank, system, cur, closed, fixed, total}`. `system` marks built-in accounts.

**Example**

```json
{}
```

```json
[
  {
    "id": "1", "name": "الأصول", "kind": "asset", "parent": null, "is_box": false, "bank": false,
    "system": true, "cur": "", "closed": false, "fixed": false, "total": {}
  }
]
```

### `account_save`

Adds an account or a cash box, or changes one when `id` is sent. A change saves every field as sent, so send them all; only `fixed` keeps its value when left out. Built-in accounts keep their kind, parent and currency.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `name` | text | **yes** | Name |
| `kind` | text | **yes** | `asset`, `liability`, `equity`, `income` or `expense`. A cash box is an `asset` |
| `id` | id | no | Account to change |
| `code` | text | no | Code of a new account, up to 10 digits. Default: the next free code |
| `parent` | id | no | Parent account. Default: the main group of `kind` |
| `is_box` | boolean | no | Cash box |
| `bank` | boolean | no | Bank account: not counted in the drawer of a shift |
| `cur` | currency | no | The only currency of the box. Default: any |
| `fixed` | boolean | no | Value the box at the rate of the day the money came in, instead of today’s rate |
| `open` | sums | no | Opening balance. It is added each time it is sent, on a change too |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the account.

**Example**

```json
{ "name": "Second drawer", "kind": "asset", "is_box": true, "cur": "USD", "open": { "USD": "50" } }
```

```json
{ "id": "1105" }
```

### `account_delete`

Deletes an account that has no entries and no accounts under it. Built-in accounts cannot be deleted.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Account. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "5110" }
```

```json
{ "id": "new-id" }
```

### `boxes`

Open cash boxes and closed ones that still hold money.

- **Permission:** Any user. Employees get the boxes with empty balances.
- **Input:** none.
- **Returns:** Accounts as in [`accounts`](#accounts). A box with `fixed` also has `held`: the value of its money at the rates of the days it came in.

**Example**

```json
{}
```

```json
[
  {
    "id": "1101", "name": "الصندوق - ليرة", "kind": "asset", "parent": "11", "is_box": true, "bank": false,
    "system": true, "cur": "SYP", "closed": false, "fixed": false, "total": { "SYP": 502800000 }
  }
]
```

### `currencies`

Currencies the shop uses, and all known currencies with the last rate from the internet.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** `{mine, all, at}`. `mine`: `{code, name, symbol, per, auto}`; `per` is units for one dollar. `all`: `{code, name, symbol, live}`; `live` is the last rate from the internet, or 0. `at`: when the rates arrived.

**Example**

```json
{}
```

```json
{
  "mine": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "per": 13000000000, "auto": false }],
  "all": [{ "code": "SYP", "name": "ليرة سورية", "symbol": "ل.س", "live": 0 }], "at": 1798057883187
}
```

### `currency_save`

Adds a currency to the shop, or changes it. `SYP` and `USD` are built in.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `code` | text | **yes** | ISO 4217 code, three letters |
| `per` | decimal | unless `auto` | Units for one US dollar, up to 6 decimals |
| `auto` | boolean | no | Follow the daily rate from the internet. Needs a rate to have arrived already |
| `name` | text | no | Name. Default: its known name |
| `symbol` | text | no | Symbol. Default: its known symbol |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "code": "EUR", "per": "0.92" }
```

```json
{ "id": "new-id" }
```

### `currency_delete`

Removes a currency that no item or balance uses.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `code` | text | **yes** | Currency code. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "code": "TRY" }
```

```json
{ "id": "new-id" }
```

### `currencies_live`

Downloads today's rates now, updates the currencies marked `auto`, and returns the same as [`currencies`](#currencies). Nothing is sent. The rate of the Syrian pound is never taken from there.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** As in [`currencies`](#currencies).

**Example** (reply shortened to the fields that matter here)

```json
{}
```

```json
{ "at": 1798057883235 }
```

## Cheques

### `checks`

Cheques, pending ones first, by due date. At most 2000; voided ones are left out.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `status` | text | no | `pending`, `collected`, `endorsed` or `bounced`. Default: all |

- **Returns:** A list of `{id, op, no, incoming, party, party_name, phone, cur, amount, bank, due, note, at, by, status, act, act_at, to_party, to_name}`. `op` is the operation that recorded the cheque, `act` the last step, and `to_party` the vendor it was endorsed to. At most 2000: pending ones first, then by due date.

**Example**

```json
{ "status": "pending" }
```

```json
[
  {
    "id": "check-id", "op": "new-id", "no": "100200", "incoming": true, "party": "ali-id", "cur": "USD",
    "amount": 400, "bank": "City Bank", "due": 1798405200000, "note": "", "at": 1798057879684, "by": "Owner",
    "status": "pending", "act": null, "act_at": null, "to_party": null, "party_name": "Ali",
    "phone": "0900000001", "to_name": null
  }
]
```

### `check_add`

Records a cheque received from a party or given to one. The party's balance changes now; the cash box changes when the cheque is collected.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `incoming` | boolean | no | `true` (default): received. `false`: given |
| `party` | id | **yes** | Customer or vendor |
| `cur` | currency | **yes** | Currency |
| `amount` | amount | **yes** | Greater than zero |
| `no` | text | **yes** | Cheque number |
| `bank` | text | no | Bank |
| `due` | date | **yes** | Due date |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation (`op` in [`checks`](#checks)); [`void`](#void) cancels it.

**Example**

```json
{
  "party": "ali-id", "cur": "USD", "amount": "20", "no": "100245", "bank": "City Bank", "due": "2027-01-20"
}
```

```json
{ "id": "new-id" }
```

### `check_act`

Next step of a pending cheque: collected, bounced, or endorsed to a vendor. An endorsed cheque can still bounce.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Cheque id from [`checks`](#checks), not the id that [`check_add`](#check_add) returns |
| `act` | text | **yes** | `collect`, `bounce` or `endorse`. Only a received cheque can be endorsed |
| `party` | id | with `endorse` | Vendor who receives the cheque |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "id": "check-id", "act": "collect" }
```

```json
{ "id": "new-id" }
```

## Cash-drawer shifts

### `shifts`

The last 200 cash-drawer shifts, newest first. Staff see only their own.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `open` | boolean | no | Only open shifts |

- **Returns:** A list of `{id, no, who, by, opened, open, note, closed, exp, counted, close_note, diff, moves, sales}`. `exp` is the money expected in the drawer, `moves` its cash movements by kind, `sales` the sales of the shift, and `diff` counted minus expected, for a closed shift. At most 200, newest first.

**Example**

```json
{ "open": true }
```

```json
[
  {
    "id": "shift-id", "no": 1, "who": "owner-device-id", "by": "Owner", "opened": 1798057879673,
    "open": { "USD": 2000 }, "note": "", "closed": null, "exp": { "SYP": 2800000, "USD": -28700 },
    "counted": null, "close_note": null, "moves": [{ "kind": "asset_buy", "total": { "USD": -30000 } }],
    "sales": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 }, "paid": { "SYP": 2800000, "USD": 200 } }
  }
]
```

### `shift_open`

Opens a shift for the current person. One shift at a time.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `open` | sums | no | Money in the drawer at the start |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the shift.

**Example**

```json
{ "open": { "SYP": "100000", "USD": "20" } }
```

```json
{ "id": "new-id" }
```

### `shift_close`

Closes a shift and returns its report: expected money, counted money and the difference. Only the shift's owner or the manager can close it.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Open shift |
| `counted` | sums | no | Counted money. A currency that is not sent counts as zero |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** The closed shift, as in [`shifts`](#shifts), with `shop`.

**Example**

```json
{ "id": "shift-id", "counted": { "USD": "963", "SYP": "5126000" } }
```

```json
{
  "id": "shift-id", "no": 1, "who": "owner-device-id", "by": "Owner", "opened": 1798057879673,
  "open": { "USD": 2000 }, "note": "", "closed": 1798057883475, "exp": { "SYP": 2800000, "USD": -28700 },
  "counted": { "SYP": 512600000, "USD": 96300 }, "close_note": "",
  "diff": { "SYP": 509800000, "USD": 125000 },
  "moves": [{ "kind": "asset_buy", "total": { "USD": -30000 } }],
  "sales": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 }, "paid": { "SYP": 2800000, "USD": 200 } },
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" }
}
```

## Installment plans

### `installments`

All installment plans with their schedules, by party name. Refused to employees when `staff_view` is `nodebt`.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** A list of plans: `{id, customer, name, phone, cur, total, count, first_due, every, payable, doc, note, at, schedule, paid, left}`. `schedule`: `{n, due, amount, paid, status, note}`, where `status` is `due`, `partial`, `late` or `paid`. Payments made outside the plan settle the oldest installments.

**Example**

```json
{}
```

```json
[
  {
    "id": "plan-id", "customer": "nour-id", "cur": "USD", "total": 3000, "count": 3,
    "first_due": 1798318800000, "note": "", "at": 1798057879686, "payable": false, "every": 0, "doc": null,
    "schedule": [{ "n": 1, "due": 1798318800000, "amount": 1000, "paid": 0, "status": "due", "note": "" }],
    "paid": 0, "left": 3000, "name": "Nour market", "phone": ""
  }
]
```

### `installment_plan`

Splits an existing debt into installments. It creates no debt; a sale with `inst` does both.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `customer` | id | **yes** | Customer, or vendor with `payable` |
| `cur` | currency | **yes** | Currency |
| `total` | amount | **yes** | Total to split, greater than zero |
| `count` | whole number | **yes** | Number of installments, 1 to 120 |
| `every` | whole number | no | Days between installments, up to 3650. Default 0: one month |
| `first_due` | date | no | First due date; a number is read as ms. Default: one month from today |
| `payable` | boolean | no | The shop owes it to a vendor |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the plan.

**Example**

```json
{ "customer": "ali-id", "cur": "USD", "total": "9", "count": "3", "first_due": "2027-01-10" }
```

```json
{ "id": "new-id" }
```

### `installment_pay`

Pays one installment, or part of it: money received from a customer, or paid to a vendor for a `payable` plan.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `plan` | id | **yes** | Plan from [`installments`](#installments) |
| `n` | whole number | **yes** | Number of the installment, from 1 |
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `for_amount` | amount | no | When `cur` is not the plan's currency: how much of the installment it settles. Default: at the exchange rate |
| `rate` | amount | no | Pounds for one dollar, for this payment only |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Default: `القسط n` (installment n) |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force) (vendor plans).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "plan": "plan-id", "n": "1", "cur": "USD", "amount": "10" }
```

```json
{ "id": "new-id" }
```

### `installment_edit`

Moves the due date of one installment, or changes its note.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `plan` | id | **yes** | Plan |
| `n` | whole number | **yes** | Number of the installment, from 1 |
| `due` | date | **yes** | New due date |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "plan": "plan-id", "n": "2", "due": "2027-03-01", "note": "Asked for more time" }
```

```json
{ "id": "new-id" }
```

### `installment_cancel`

Cancels a plan on which nothing has been paid. The debt itself stays.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Plan. An unknown id is accepted and changes nothing |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "plan-id" }
```

```json
{ "id": "new-id" }
```

## Staff and payroll

### `staff`

Staff with their permissions and their payroll for a month.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `month` | month | no | Month. Default: this month |

- **Returns:** A list of `{id, name, salary, cur, active, manager, has_pin, perms, commission, wh, cash, phone, paid, advances}`. `perms` is text separated by commas, `paid` is the salary paid for the month, and `advances` what is still owed from advances.

**Example**

```json
{ "month": "2026-12" }
```

```json
[
  {
    "id": "sara-id", "name": "Sara", "salary": 20000, "cur": "USD", "active": true, "manager": false,
    "has_pin": true, "perms": "discount,return", "commission": 100, "wh": "", "cash": "", "phone": "",
    "paid": 0, "advances": 0
  }
]
```

### `staff_names`

Active staff, for choosing a sales representative.

- **Permission:** Any user.
- **Input:** none.
- **Returns:** A list of `{id, name}`.

**Example**

```json
{}
```

```json
[{ "id": "sara-id", "name": "Sara" }]
```

### `staff_save`

Adds a staff member, or changes one when `id` exists; when changing, fields that are not sent stay as they are.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | no | Staff member to change; empty adds a new one |
| `name` | text | new person | Name |
| `salary` | amount | no | Monthly salary. Default 0 |
| `cur` | currency | no | Currency of the salary. Default `SYP` |
| `phone` | text | no | Phone |
| `active` | boolean | no | Default `true`. `false` blocks signing in |
| `manager` | boolean | no | Full rights on the manager's device, and sees costs and profits |
| `pin` | text | no | 4 to 8 digits. Empty keeps the old one, `-` removes it |
| `perms` | list | no | [Permissions](#permissions). Unknown names are ignored |
| `commission` | amount | no | Percent of net sales |
| `wh` | id | no | Default warehouse |
| `cash` | id | no | Default cash box |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the staff member.

**Example**

```json
{
  "name": "Omar", "salary": "180", "cur": "USD", "pin": "4321", "perms": ["discount", "return"],
  "commission": "2"
}
```

```json
{ "id": "new-id" }
```

### `salary_pay`

Pays the salary of a month.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `staff` | id | **yes** | Staff member |
| `amount` | amount | no | Gross amount before the deduction. Default: the salary |
| `deduct` | amount | no | Part taken against earlier advances |
| `month` | month | no | Month paid. Default: this month |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "staff": "sara-id", "deduct": "20", "month": "2026-12" }
```

```json
{ "id": "new-id" }
```

### `advance`

Pays an advance on salary, in the salary's currency.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `staff` | id | **yes** | Staff member |
| `amount` | amount | **yes** | Greater than zero |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |
| `note` | text | no | Free note |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "staff": "sara-id", "amount": "20" }
```

```json
{ "id": "new-id" }
```

## Fixed assets

### `assets`

Fixed assets with their depreciation and book value.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of `{id, name, code, category, cur, cost, salvage, life, bought_at, disposed, depreciated, book}`. `life` is in months and `book` is the value left.

**Example**

```json
{}
```

```json
[
  {
    "id": "fridge-id", "name": "Fridge", "code": "", "category": "", "cur": "USD", "cost": 30000,
    "salvage": 6000, "life": 48, "bought_at": 1798057879687, "disposed": false, "depreciated": 0,
    "book": 30000
  }
]
```

### `asset_buy`

Buys a fixed asset, from a cash box or on a vendor’s account.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `name` | text | **yes** | Name |
| `cur` | currency | **yes** | Currency |
| `cost` | amount | **yes** | Greater than zero |
| `salvage` | amount | no | Value at the end of its life. Default 0 |
| `life_months` | whole number | **yes** | Life in months, 1 or more |
| `vendor` | id | no | Buy on this vendor’s account. Default: paid from the cash box |
| `code` | text | no | Code |
| `category` | text | no | Category |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Also accepts:** [`date`](#common-fields), [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the asset.

**Example**

```json
{ "name": "Printer", "cur": "USD", "cost": "120", "salvage": "20", "life_months": "24" }
```

```json
{ "id": "new-id" }
```

### `asset_edit`

Changes the name, code and category of an asset. All three are saved as sent.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Asset. An unknown id is accepted and changes nothing |
| `name` | text | no | Name |
| `code` | text | no | Code |
| `category` | text | no | Category |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "fridge-id", "name": "Display fridge", "category": "Equipment" }
```

```json
{ "id": "new-id" }
```

### `depreciate`

Records the straight-line depreciation of a month for all assets. A month is recorded once per asset.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `month` | month | no | Month. Default: this month |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "month": "2026-12" }
```

```json
{ "id": "new-id" }
```

### `asset_dispose`

Sells an asset or writes it off; the difference from its book value is a profit or a loss.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Asset |
| `amount` | amount | no | Sale price. Default 0: written off |
| `cash` | id | no | Cash box that receives or gives the money; it must accept the currency. Default: the user's own box if it accepts the currency, otherwise the shop's box for that currency |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "fridge-id", "amount": "250" }
```

```json
{ "id": "new-id" }
```

## Control and reports

### `review_queue`

Employees' operations that the manager has not reviewed yet, newest first, at most 300.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** A list of operations as in [`audit`](#audit). `warn` is there when an employee sold at another price or gave a discount without permission. At most 300.

**Example**

```json
{}
```

```json
[
  {
    "id": "new-id", "at": 1798057884205, "rec": 1798057884205, "by": "Sara",
    "text": "بيع نقداً (زبون نقدي): 3 دولار", "employee": true, "voided": false, "voidable": true,
    "reviewed": false
  }
]
```

### `review`

Marks operations as reviewed.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `ids` | list | no | Operation ids. Unknown ids are ignored |
| `id` | id | no | One operation, when `ids` is not sent |

- **Returns:** An empty object.

**Example**

```json
{ "ids": ["sale-id"] }
```

```json
{}
```

### `audit`

Audit log: every operation, newest first, with a description in Arabic.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `q` | text | no | Search words in the description or the author |
| `limit` | JSON number | no | 1 to 1000. Default 100 |
| `offset` | JSON number | no | Rows to skip. Default 0 |

- **Returns:** A list of `{id, at, rec, by, text, employee, voided, voidable, reviewed}`. `at` is the document date and `rec` the time it was recorded.

**Example**

```json
{ "limit": 1 }
```

```json
[
  {
    "id": "new-id", "at": 1798057879692, "rec": 1798057879692, "by": "Owner", "text": "حفظ عملة: ليرة تركية",
    "employee": false, "voided": false, "voidable": false, "reviewed": false
  }
]
```

### `void`

Voids a document: its entries and stock movements are cancelled, and it stays in the log. Void the returns of an invoice first.

- **Permission:** `delete`. Employees can void only sales, sale returns, returns without an invoice from a customer, and payments received.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `id` | id | **yes** | Operation: an invoice, return, voucher or stock document |

- **Also accepts:** [`force`](#warnings-and-force).
- **Returns:** `{id}`: id of the recorded operation.

**Example**

```json
{ "id": "payment-id" }
```

```json
{ "id": "new-id" }
```

### `rejected_clear`

On an employee's device: hides the list of operations that the manager refused (`rejected` in [`status`](#status)).

- **Permission:** Any user.
- **Input:** none.
- **Returns:** An empty object.

**Example**

```json
{}
```

```json
{}
```

### `dashboard`

Figures for the home page. Employees get their own day instead.

- **Permission:** Any user.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `from` | date | no | Start of `period`. Default: today |

- **Returns:** For the manager: `today` and `month` (`count`, `total`; `month` also `profits`), `receivable`, `payable`, `boxes`, counters (`low_stock`, `expiring`, `installments_due`, `checks_due`, `over_limit`, `alerts`, `review`), `period` (`from`, `count`, `sales`, `purchases`, `credit`, `profits`, `expenses`), `chart` (14 days: `at`, `total` sales, `in` money received), `debtors` (5) and `top_items` (5). For employees: `{today, month, collected, rep}`, where `rep` is their row in the `reps` report.

**Example**

```json
{}
```

```json
{
  "today": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 } },
  "month": { "count": 2, "total": { "SYP": 2800000, "USD": 1200 }, "profits": { "SYP": 600000, "USD": -589 } },
  "receivable": { "USD": 3500 }, "payable": { "USD": 3800 },
  "boxes": [
    {
      "id": "1101", "name": "الصندوق - ليرة", "kind": "asset", "parent": "11", "is_box": true, "bank": false,
      "system": true, "cur": "SYP", "closed": false, "fixed": false, "total": { "SYP": 502800000 }
    }
  ],
  "low_stock": 1, "expiring": 1, "installments_due": 1, "checks_due": 1, "over_limit": 0, "alerts": 4,
  "review": 0,
  "period": {
    "from": 1797973200000, "count": 3, "sales": { "SYP": 2800000, "USD": 1200 },
    "purchases": { "USD": 3800 }, "credit": { "USD": 1000 }, "profits": { "SYP": 600000, "USD": -589 },
    "expenses": { "USD": 1000 }
  },
  "chart": [{ "at": 1796850000000, "total": {}, "in": {} }],
  "debtors": [
    {
      "id": "nour-id", "name": "Nour market", "phone": "", "kind": "both", "address": "", "grp": "",
      "lim": 0, "lim_cur": "", "tier": 1, "rep": "", "acc_cur": "", "note": "", "total": { "USD": 3000 },
      "pay": {}
    }
  ],
  "top_items": [
    {
      "item": "tea-id", "name": "Tea 400 g", "cur": "USD", "qty": 4000, "revenue": 1200, "cost": 789,
      "profit": 411
    }
  ]
}
```

### `alerts`

Low stock, items that expire within 30 days, installments and cheques due within 7 days, and customers above their debt limit.

- **Permission:** Manager only.
- **Input:** none.
- **Returns:** `{count, low, expiring, installments, checks, limits}`. The lists are the `low_stock`, `expiry` and `installments` [reports](#reports), [`checks`](#checks), and `{id, name, cur, balance, limit}`.

**Example**

```json
{}
```

```json
{
  "count": 4,
  "low": [
    {
      "id": "milk-id", "name": "Milk", "unit": "قطعة", "qty": 4000, "min_qty": 6000, "category": "",
      "shelf": ""
    }
  ],
  "expiring": [
    {
      "id": "milk-id", "name": "Milk", "unit": "قطعة", "cur": "USD", "qty": 4000, "cost": 90,
      "expiry": "2027-01-05", "shelf": ""
    }
  ],
  "installments": [
    {
      "customer": "nour-id", "name": "Nour market", "phone": "", "plan": "plan-id", "cur": "USD",
      "payable": false, "n": 1, "due": 1798318800000, "amount": 1000, "status": "due", "note": ""
    }
  ],
  "checks": [
    {
      "id": "check-id", "op": "new-id", "no": "100200", "incoming": true, "party": "ali-id", "cur": "USD",
      "amount": 400, "bank": "City Bank", "due": 1798405200000, "note": "", "at": 1798057879684,
      "by": "Owner", "status": "pending", "act": null, "act_at": null, "to_party": null, "party_name": "Ali",
      "phone": "0900000001", "to_name": null
    }
  ],
  "limits": []
}
```

### `report`

Runs one report by name.

- **Permission:** Any user. Employees can open `daily` (their own day), and with `reports` also `low_stock`, `expiry`, `slow`, `aging`, `installments` and `overdue`.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `name` | text | **yes** | Report name from the table below |
| `from` | date | no | First day. Default: start of this month (`daily`: today; `trial`: from the beginning) |
| `to` | date | no | Last day of the period, included. Default: no end |
| `account` | id | for `ledger` | Account |
| `party` | id | no | `ledger`: only this party |
| `side` | text | no | `aging`: see below |
| `wh` | id | no | `inventory`: one warehouse |
| `method` | text | no | `inventory`: `fifo` values stock by the latest purchases. Default: average cost |
| `days` | whole number | no | `slow`: 60, `expiry` and `overdue`: 30 by default |
| `month` | month | no | `payroll`: default this month |
| `who` | id | no | `daily`: one person or device. Needs `reports`; without it employees get their own |

- **Returns:** `{report, from, to, shop}`; `report` depends on the name. `to` is `null` when there is no end date.

**Example**

```json
{ "name": "trial" }
```

```json
{
  "report": {
    "rows": [
      {
        "id": "1101", "name": "الصندوق - ليرة", "kind": "asset", "open": {}, "dr": { "SYP": 502800000 },
        "cr": {}, "total": { "SYP": 502800000 }
      }
    ],
    "dr": { "SYP": 612800000, "USD": 138360 }, "cr": { "SYP": 612800000, "USD": 138360 }, "open_dr": {},
    "open_cr": {}, "move_dr": { "SYP": 615000000, "USD": 170649 },
    "move_cr": { "SYP": 615000000, "USD": 170649 }, "balanced": true
  },
  "from": 1796072400000, "to": null,
  "shop": { "name": "My shop", "phone": "", "address": "", "tax_no": "", "footer": "", "logo": "" }
}
```

## Reports

Names for [`report`](#report). *Staff* means employees with the `reports` permission can open it. Amounts are per currency unless the row has a `cur`.

| Name | Shows | Extra fields | Staff | `report` in the reply |
|---|---|---|---|---|
| `trial` | Trial balance | `from`, `to` | no | `{rows, dr, cr, open_dr, open_cr, move_dr, move_cr, balanced}`; a row is `{id, name, kind, open, dr, cr, total}` |
| `balance` | Balance sheet | `to` | no | `{assets, liabilities, equity, assets_total, liabilities_total, equity_total, balanced}`; a row is `{id, name, total}` |
| `income` | Income statement | `from`, `to` | no | `{income, expense, income_total, expense_total, net}`; a row is `{id, name, total}` |
| `ledger` | One account, at most 5000 lines | `account`, `party`, `from`, `to` | no | `{account, name, kind, open, lines, total}`; a line is `{id, ref, at, kind, no, memo, by, cur, amount, party, party_name, balance}` |
| `journal` | Journal entries, newest first, at most 500 | `from`, `to` | no | A list of `{id, ref, at, by, kind, no, memo, voided, lines}`; a line is `{account, name, cur, amount, party, party_name}` |
| `cash` | Cash flow by kind of operation | `from`, `to` | no | `{in, out, rows}`; a row is `{kind, cur, cash_in, cash_out}` |
| `aging` | Age of debts | `side`: `p` for vendors, anything else for customers | yes | `{rows, totals}`; a row is `{party, name, phone, cur, balance, buckets, days}`. `buckets`: up to 30, 60, 90 and over 90 days |
| `inventory` | Stock and its value | `wh`, `method` | no | `{rows, total}`; a row is `{id, name, unit, cur, category, shelf, cost, cost_m, val, price, min_qty, qty, value}` |
| `low_stock` | Items at or below their `min_qty`, when it is set | | yes | A list of `{id, name, unit, qty, min_qty, category, shelf}` |
| `expiry` | Items that expire soon | `days` (30) | yes | A list of `{id, name, unit, cur, qty, cost, expiry, shelf}` |
| `slow` | Items in stock that did not sell | `days` (60) | yes | A list of `{id, name, unit, cur, qty, cost, last_sale}` |
| `profit_items` | Profit by item | `from`, `to` | no | A list of `{item, name, cur, qty, revenue, cost, profit}` |
| `discounts` | Discounts given and received | `from`, `to` | no | `{rows, totals}`; a row is `{doc, id, no, at, by, party_name, total}`, and `totals` is by kind of document |
| `installments` | Installments that are late or due within 7 days | | yes | A list of `{customer, name, phone, plan, cur, payable, n, due, amount, status, note}` |
| `overdue` | Customers with a late installment or an old debt | `days` (30) | yes | A list of `{id, name, phone, total, days, why}` |
| `payroll` | Salaries and advances | `month` | no | As in [`staff`](#staff) |
| `assets` | Fixed assets | | no | As in [`assets`](#assets) |
| `reps` | Sales representatives | `from`, `to` | no | A list of `{id, name, count, total, returns, collected, pct, commission}` |
| `daily` | Everything recorded in a day or a period, at most 5000 rows | `from`, `to`, `who` | own day without `reports` | `{in, out, rows}`; a row is `{id, ref, at, kind, no, memo, by, party_name, total, doc_total}` |
