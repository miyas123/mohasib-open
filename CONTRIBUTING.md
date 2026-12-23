# Contributing | المساهمة

[English](#english) | [العربية](#العربية)

## English

Bug reports, fixes and new features are welcome. For a large change, open an issue first so that we agree on the idea.
For a security problem, do not open an issue: see [SECURITY.md](SECURITY.md).

### Run the project

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22 or newer.

```bash
git clone https://github.com/miyas123/mohasib-open && cd mohasib-open
npm run dev        # http://127.0.0.1:8080, the interface with the real core
```

Its data is in `devdata/`; delete that folder to start again. Changes in `ui/` appear after a page reload, and changes in `core/` after you restart the command.

The desktop app needs the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) of your system: `npm install`, then `npx tauri dev`. Android is in [docs/BUILD.md](docs/BUILD.md).

### Run the tests

```bash
npm test               # the core
npm run test:devices   # a manager and employees on separate devices
npm run test:audit     # edge cases
npm install --no-save playwright && npx playwright install chromium
npm run test:ui        # the interface in a browser
```

Close Mohasib and `npm run dev` before `npm test`: one test needs UDP port 47322. GitHub runs all of these on every push to `main`, in your fork too once you enable Actions there.

### Where things are

| To change | Look in |
|---|---|
| A command | `core/src/api.rs`, described in [docs/API.md](docs/API.md) |
| A report | `core/src/reports.rs` or `core/src/views.rs` |
| What is stored | `core/src/ops.rs` (operations), `core/src/post.rs` (their effect) |
| A screen | `ui/`, one file per section |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (Arabic) explains the design. `cargo doc -p mohasib-core --no-deps --open` shows the types and functions with English comments.

### Example: add a command

A `tip` command that records a tip as other income. Each block below goes in one place.

**1.** In `core/src/api.rs`, function `run`, add an arm above `"expense" | "income" => {`:

<!-- example: core/src/api.rs, before `            "expense" | "income" => {` -->
```rust
            "tip" => {
                let (cur, amount) = money_in(a)?;
                let cash = cx.cash(st, a, cur)?;
                ok(cx.record(st, Op::Income { account: chart::OTHER_INCOME.into(), cur, amount, note: "إكرامية".into(), cash })?)
            }
```

`cx.record` checks the operation, saves it and posts its entry. Do not write to the tables yourself: only what is in the log is synced and backed up.

**2.** Decide who may use it. A new command is for the manager only. To open it to employees, add it to `perm_of` in `api.rs`. When it records something, its operation must also be allowed in `Op::employee_perm` (`ops.rs`) and `accept_remote` (`sync.rs`), because the manager's device checks again. A command that only reads goes in `READ_ONLY` too.

**3.** Add a test at the end of `core/tests/features.rs`:

<!-- example: core/tests/features.rs, end -->
```rust
#[test]
fn tip_is_other_income() {
    let m = manager(48880);
    call(&m, "tip", json!({"cur": "USD", "amount": "2"}));
    let trial = call(&m, "report", json!({"name": "trial"}))["report"].clone();
    assert_eq!(trial["balanced"], true);
    let row = trial["rows"].as_array().unwrap().iter().find(|r| r["id"] == "4103").unwrap().clone();
    assert_eq!(row["total"], json!({"USD": -200})); // amounts are × 100, and income is a credit
    err(&m, "tip", json!({"cur": "USD", "amount": "0"}));
}
```

**4.** Run `npm test`. It now fails and names the command, because it is not in the documentation yet:

```text
add these commands to docs/API.md (### `name`): ["tip"]
```

**5.** In `docs/API.md`, add ``[`tip`](#tip)`` to the *All commands* table, and this section above ``### `expense` ``:

<!-- example: docs/API.md, before "### `expense`" -->
````markdown
### `tip`

Records a tip as other income.

- **Permission:** Manager only.
- **Input:**

| Field | Type | Required | Meaning |
|---|---|---|---|
| `cur` | currency | **yes** | Currency of `amount` |
| `amount` | amount | **yes** | Greater than zero |
| `cash` | id | no | Cash box that receives it |

- **Also accepts:** [`date`](#common-fields).
- **Returns:** `{id}`: id of the operation; [`void`](#void) cancels it.

**Example**

```json
{ "cur": "USD", "amount": "2" }
```

```json
{ "id": "new-id" }
```

````

`npm test` passes again. Try the command while `npm run dev` is running, after setting up a shop in the browser:

```bash
curl -d '{"cur": "USD", "amount": "2"}' http://127.0.0.1:8080/api/tip
```

### Example: add a report

A `by_user` report: how much each user sold.

**1.** In `core/src/reports.rs`, at the end:

<!-- example: core/src/reports.rs, end -->
```rust
/// Sales of each user in a period, before returns.
pub fn sales_by_user(s: &Store, from: i64, to: i64) -> R<Vec<Value>> {
    s.rows(
        "SELECT who, by, COUNT(*) AS count, sums_add(total, 1) AS total FROM sales
         WHERE voided=0 AND at>=?1 AND at<=?2 GROUP BY who ORDER BY count DESC",
        params![from, to],
    )
}
```

`sums_add` adds amounts of each currency on its own. Always leave out voided documents.

**2.** In `core/src/api.rs`, function `report`, above the `"daily"` arm:

<!-- example: core/src/api.rs, before `            "daily" => {` -->
```rust
            "by_user" => json!(reports::sales_by_user(st, from, to)?),
```

A new report is for the manager only. To show it to employees with the `reports` permission, add its name to `STAFF_REPORTS`, and `all: true` to its line in the next step.

**3.** In `ui/reports.js`, add it to `REPORTS`, with the same name. The page then lists it, filters it by date, prints it and exports it:

<!-- example: ui/reports.js, before `  reps: {` -->
```js
  by_user: { t: 'مبيعات كل مستخدم', d: 'عدد فواتيره ومجموعها', g: 'المبيعات', f: ['range'], build: (r) => ({ tables: [{ head: ['المستخدم', 'الفواتير', 'المجموع'], rows: r.map((x) => [esc(x.by), String(x.count), stack(x.total)]) }] }) },
```

**4.** Add a test at the end of `core/tests/features.rs`, and a row to the *Reports* table in `docs/API.md`:

<!-- example: core/tests/features.rs, end -->
```rust
#[test]
fn report_by_user() {
    let m = manager(48881);
    let tea = call(&m, "item_save", json!({"name": "شاي", "cur": "USD", "price": "3", "cost": "2", "qty": "10"}));
    let sale = json!({"lines": [{"item": tea["id"], "qty": "1"}]});
    call(&m, "sale", sale.clone());
    let voided = call(&m, "sale", sale);
    call(&m, "void", json!({"id": voided["id"]}));
    let rows = call(&m, "report", json!({"name": "by_user"}))["report"].clone();
    assert_eq!(rows[0]["count"], 1);
    assert_eq!(rows[0]["total"], json!({"USD": 300}));
}
```

### Rules of the core

- **The log is the truth.** Every change is an operation, and nothing in the log is edited or deleted. `Store::apply` gives the same state for the same log on every device, so it reads neither the clock nor anything local.
- **Whole numbers only:** amounts × 100, quantities × 1000. Never use floating point for them, and never add two currencies.
- **Every entry balances** in each currency on its own.
- **Old data must open.** A new field in an operation needs a default. When you change the state tables or how operations are posted, raise `STATE_VERSION` in `store.rs`. When the meaning of what devices exchange changes, raise `PROTO` in `sync.rs`.
- **No new library** when a few lines do the job.
- **Errors are shown to the user**, so they are in Arabic and say what to do.
- `ui/` must run on Chrome 66: no `?.`, `??` or `flat()`. The interface test refuses them.

### Before a pull request

- The tests pass, and new behaviour has a test.
- New commands and fields are in `docs/API.md`, and visible changes are in `CHANGELOG.md`.
- No real shop data, keys or personal details in code, tests or screenshots.

Your contribution is published under the [MIT licence](LICENSE).

## العربية

<div dir="rtl">

البلاغات والإصلاحات والمزايا الجديدة مرحّب بها. قبل تغيير كبير افتح Issue لنتفق على الفكرة. والمشكلة الأمنية لا تُكتب في Issue: انظر [SECURITY.md](SECURITY.md).

**التشغيل:** تحتاج Rust وNode.js 22 أو أحدث، ثم `npm run dev` وافتح `http://127.0.0.1:8080`. بيانات التجربة في مجلد `devdata`، واحذفه لتبدأ من جديد.

**الاختبارات:** `npm test` للنواة، و`npm run test:devices` لجهاز المدير وأجهزة الموظفين، و`npm run test:audit`، و`npm run test:ui` بعد تثبيت Playwright. أغلق محاسب قبل `npm test`.

**إضافة أمر:** المثال الكامل أعلاه (`tip`). أضف فرعاً في الدالة `run` في `core/src/api.rs`، وسجّل التغيير بـ `cx.record`، وحدّد من يستعمله، وأضف اختباراً، ثم وثّقه في `docs/API.md`. الاختبار `every_command_is_documented` يفشل ويسمّي الأمر حتى توثّقه.

**إضافة تقرير:** المثال الكامل أعلاه (`by_user`). اكتب الاستعلام في `core/src/reports.rs`، وأضف اسمه في الدالة `report` في `api.rs`، ثم أضفه بالاسم نفسه إلى `REPORTS` في `ui/reports.js`، فيُعرض ويُطبع ويُصدَّر.

**قواعد النواة:**

- السجل هو الحقيقة: كل تغيير عملية، ولا يُعدَّل منه شيء ولا يُحذف. و`apply` تعطي الحالة نفسها من السجل نفسه على كل جهاز.
- أعداد صحيحة فقط: المبالغ ×100 والكميات ×1000، ولا تُجمع عملتان معاً، وكل قيد متوازن في كل عملة.
- البيانات القديمة يجب أن تُفتح: لكل حقل جديد قيمة افتراضية. ارفع `STATE_VERSION` إن تغيّرت الجداول أو القيود، و`PROTO` إن تغيّر معنى ما تتبادله الأجهزة.
- بلا مكتبات جديدة ما دامت أسطر قليلة تكفي، ورسائل الخطأ بالعربية وتقول للمستخدم ماذا يفعل.
- بلا بيانات محل حقيقية ولا مفاتيح ولا معلومات شخصية في الكود أو الصور.

مساهمتك تُنشر برخصة [MIT](LICENSE).

</div>
