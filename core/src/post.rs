//! Applies operations to the state: stock, cost, documents, and a balanced double entry for each financial operation.
//!
//! تطبيق العمليات على الحالة: المخزون والتكلفة والمستندات، وقيد مزدوج متوازن لكل عملية مالية.
//! كل عملة تتوازن وحدها (مدين = دائن)، وتصريف العملات يمر بحساب «تصريف العملات».

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::chart::{self, home_box};
use crate::money::{div_round, fold, line_total, mul_div, value_m};
use crate::ops::{Bill, BillLine, Cur, Envelope, Line, Op, Pay, Rates, RetLine, Sums, Terms};
use crate::store::{e, Store, R};

/// سطر قيد: (الحساب، العملة، المبلغ: موجب مدين وسالب دائن، الطرف)
type L = (String, Cur, i64, Option<String>);

fn l(acc: &str, cur: Cur, amount: i64, party: Option<&str>) -> L {
    (acc.to_string(), cur, amount, party.map(String::from))
}

fn wh_of(w: &Option<String>) -> String {
    w.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "main".into())
}

/// تكلفة الوحدة (×100000) من قيمة كمية
fn unit_cost(value: i64, qty: i64) -> i64 {
    div_round(value as i128 * 1_000_000, qty as i128)
}

/// (متوسط التكلفة، القيمة) لكمية قيمتها `val`. الكمية الصفر بلا قيمة، وقيمة بعكس إشارة كميتها تعود إلى المتوسط `avg`
fn balance(qty: i64, val: i64, avg: i64) -> (i64, i64) {
    match qty {
        0 => (avg, 0),
        _ if val == 0 || (val > 0) == (qty > 0) => (unit_cost(val, qty), val),
        _ => (avg, value_m(qty, avg)),
    }
}

/// يوزّع مبلغاً (خصماً أو نقلاً) على الأسطر بنسبة قيمها، والباقي من التقريب على آخرها
pub(crate) fn spread(amount: i64, weights: &[i64]) -> Vec<i64> {
    let sum: i64 = weights.iter().sum();
    let mut left = amount;
    let n = weights.len();
    weights
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let x = if i + 1 == n { left } else if sum == 0 { 0 } else { mul_div(amount, *w, sum) };
            left -= x;
            x
        })
        .collect()
}

/// عملات الأسطر
fn line_curs(lines: &[Line]) -> Vec<Cur> {
    let mut v: Vec<Cur> = lines.iter().map(|l| l.cur).collect();
    v.sort();
    v.dedup();
    v
}

/// مبالغ الأسطر بعد خصم الفاتورة: (المجموع قبل الخصم لكل عملة، قيمة كل سطر، صافيه)
pub(crate) fn nets(lines: &[Line], terms: &Terms) -> (Sums, Vec<i64>, Vec<i64>) {
    let totals: Vec<i64> = lines.iter().map(Line::total).collect();
    let mut net = totals.clone();
    let mut sub = Sums::default();
    for cur in line_curs(lines) {
        let at: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].cur == cur).collect();
        let w: Vec<i64> = at.iter().map(|i| totals[*i]).collect();
        sub[cur] = w.iter().sum();
        for (i, d) in at.iter().zip(spread(terms.disc[cur], &w)) {
            net[*i] -= d;
        }
    }
    (sub, totals, net)
}

/// Net total of a document per currency: lines − discount + tax + delivery.
///
/// صافي الفاتورة لكل عملة: الأسطر − الخصم + الضريبة + النقل
pub fn doc_total(lines: &[Line], t: &Terms) -> Sums {
    nets(lines, t).0.sub(&t.disc).add(&t.tax).add(&t.ship)
}

/// كل عملة وردت في هذه المجاميع
fn curs_of(sums: &[&Sums]) -> Vec<Cur> {
    let mut v: Vec<Cur> = sums.iter().flat_map(|s| s.curs()).collect();
    v.sort();
    v.dedup();
    v
}

/// سطر الفاتورة كما يُحفظ: total قيمته، net بعد حصته من خصم الفاتورة، cv تكلفته
fn stored_line(x: &Line, total: i64, net: i64, cost_m: i64, cv: i64) -> Value {
    json!({"item": x.item, "name": x.name, "qty": x.qty, "price": x.price, "cur": x.cur, "packs": x.packs, "unit": x.unit, "disc": x.disc, "note": x.note, "bill": x.bill,
           "total": total, "net": net, "cost": div_round(cost_m as i128, 1000), "cv": cv})
}

/// طرف التسديد من قيد المستند
struct Settled {
    legs: Vec<L>,
    /// ما سُدّد نقداً (بعملة المستند)
    paid: Sums,
    /// بقي شيء على حساب الطرف
    credit: bool,
}

/// تسديد مرتجع كما سُدّدت فاتورته: إن حُوّلت بسعر صرف يُرد بالعملة والسعر نفسيهما
fn mirror(orig: &Terms, amt: &Sums, credit: bool) -> Vec<Pay> {
    amt.iter()
        .filter_map(|(cur, a)| {
            let find = |any: bool| orig.pay.iter().find(|p| p.for_cur == cur && p.cur != cur && (any || p.credit == credit) && p.for_amount > 0);
            // فاتورة بعملة واحدة: يُرد بعملتها ولو اختلفت الطريقة (بيعت بالدين ورُدّت نقداً)
            let p = find(false).or_else(|| orig.bill.as_ref().and_then(|_| find(true)))?;
            let cash = if p.credit == credit { p.cash.clone() } else { None };
            Some(Pay { cur: p.cur, amount: mul_div(a, p.amount, p.for_amount), for_cur: cur, for_amount: a, cash, credit })
        })
        .collect()
}

/// مبلغ المرتجع بعملة فاتورته كما رُدّ
fn ret_bill(orig: &Terms, lines: &[Value], total: &Sums, pays: &[Pay]) -> Option<Bill> {
    let b = orig.bill.as_ref()?;
    let sub: i64 = lines.iter().filter_map(|x| x["bill"]["total"].as_i64()).sum();
    let of = |c: Cur, f: &dyn Fn(&Value) -> i64| lines.iter().filter(|x| x["cur"] == c.code()).map(f).sum::<i64>();
    let total: i64 = total
        .iter()
        .map(|(c, v)| match pays.iter().find(|p| p.for_cur == c && p.cur == b.cur) {
            Some(p) => p.amount,
            None if c == b.cur => v,
            None => mul_div(v, of(c, &|x| x["bill"]["total"].as_i64().unwrap_or(0)), of(c, &|x| x["total"].as_i64().unwrap_or(0))),
        })
        .sum();
    // ما يفرق عن قيمة الأسطر: حصتها من خصم الفاتورة أو ضريبتها
    Some(Bill { cur: b.cur, per: b.per, sub, disc: (sub - total).max(0), tax: (total - sub).max(0), ship: 0, total })
}

impl Store {
    /// يسجّل قيداً متوازناً لكل عملة. أسطر الصفر تُهمل.
    fn post(&self, env: &Envelope, kind: &str, memo: &str, lines: Vec<L>) -> R<()> {
        self.post_as(env, &env.id, &env.id, kind, memo, lines)
    }

    /// قيد برقم خاص (id) يُلغى مع المستند `doc`
    fn post_as(&self, env: &Envelope, id: &str, doc: &str, kind: &str, memo: &str, lines: Vec<L>) -> R<()> {
        let lines: Vec<L> = lines.into_iter().filter(|x| x.2 != 0).collect();
        if lines.is_empty() {
            return Ok(());
        }
        let mut sum = Sums::default();
        lines.iter().for_each(|x| sum[x.1] += x.2);
        if !sum.is_zero() {
            return Err(format!("قيد غير متوازن ({kind}): {}", json!(sum)));
        }
        // السندات لها أرقام متسلسلة للطباعة
        let voucher = matches!(kind, "payment" | "payment_back" | "vendor_payment" | "vendor_back" | "expense" | "income" | "cash_in" | "cash_out");
        let no = if voucher { Some(self.next_no("voucher_no")?) } else { None };
        self.conn
            .execute(
                "INSERT INTO journal(id,ref,at,rec,by,who,kind,no,memo) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![id, doc, env.at, env.recorded(), env.by, env.who(), kind, no, memo],
            )
            .map_err(e)?;
        for (acc, cur, amount, party) in lines {
            self.conn
                .execute("INSERT INTO jlines(jid,account,cur,amount,party) VALUES(?1,?2,?3,?4,?5)", params![id, acc, cur.code(), amount, party])
                .map_err(e)?;
        }
        Ok(())
    }

    /// الصندوق الذي يقع عليه المبلغ: المختار ما دام مفتوحاً، وإلا صندوق العملة، وإلا صندوق عام، وإلا يُنشأ للعملة صندوق
    pub(crate) fn cash_of(&self, c: &Option<String>, cur: Cur) -> R<String> {
        if let Some(id) = c.as_deref().filter(|s| !s.is_empty()) {
            if self.int("SELECT COUNT(*) FROM accounts WHERE id=?1 AND closed=1", [id])? == 0 {
                return Ok(id.into());
            }
        }
        let home = home_box(cur);
        let found = self.row(
            "SELECT id FROM accounts WHERE is_box=1 AND closed=0 AND (cur=?1 OR (cur='' AND bank=0 AND id<>?3)) ORDER BY cur<>?1, id<>?2, id LIMIT 1",
            params![cur.code(), home, chart::BANK],
        )?;
        if let Some(b) = found {
            return Ok(b["id"].as_str().unwrap_or_default().into());
        }
        self.conn
            .execute(
                "INSERT INTO accounts(id,name,kind,parent,is_box,cur) VALUES(?1,?2,'asset','11',1,?3) ON CONFLICT(id) DO UPDATE SET closed=0",
                params![home, format!("الصندوق - {}", crate::currencies::name(cur)), cur.code()],
            )
            .map_err(e)?;
        Ok(home)
    }

    /// يسدّد المستند: الدفعات المذكورة، ثم الباقي على حساب الطرف (credit) أو من الصندوق.
    /// sign: +1 يدخل إلينا (بيع)، −1 يخرج منا (شراء، رد مبلغ).
    #[allow(clippy::too_many_arguments)]
    fn settle(&self, total: &Sums, pays: &[Pay], credit: bool, party: Option<&str>, acc: &str, cash: &Option<String>, sign: i64) -> R<Settled> {
        let mut s = Settled { legs: vec![], paid: Sums::default(), credit: false };
        let mut left = total.clone();
        let mut add = |on_credit: bool, box_id: &Option<String>, cur: Cur, amount: i64, for_cur: Cur, for_amount: i64| -> R<()> {
            let on_credit = on_credit && party.is_some();
            let side = if on_credit { l(acc, cur, sign * amount, party) } else { l(&self.cash_of(box_id, cur)?, cur, sign * amount, None) };
            s.legs.push(side);
            if cur != for_cur {
                s.legs.push(l(chart::EXCHANGE, cur, -sign * amount, None));
                s.legs.push(l(chart::EXCHANGE, for_cur, sign * for_amount, None));
            }
            if on_credit {
                s.credit |= for_amount != 0;
            } else {
                s.paid[for_cur] += for_amount;
            }
            Ok(())
        };
        for p in pays {
            let amount = if p.cur == p.for_cur { p.for_amount } else { p.amount };
            left[p.for_cur] -= p.for_amount;
            add(p.credit, if p.cash.is_some() { &p.cash } else { cash }, p.cur, amount, p.for_cur, p.for_amount)?;
        }
        for (cur, x) in left.iter() {
            add(credit, cash, cur, x, cur, x)?;
        }
        Ok(s)
    }

    fn next_no(&self, key: &str) -> R<i64> {
        let n = self.setting(key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) + 1;
        self.set_setting(key, &n.to_string())?;
        Ok(n)
    }

    /// (الكمية، التكلفة ×100000، العملة، الاسم)
    fn item_row(&self, id: &str) -> R<Option<(i64, i64, Cur, String)>> {
        let r: Option<(i64, i64, String, String)> = self
            .conn
            .query_row("SELECT qty, cost_m, cur, name FROM items WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .map_err(e)?;
        Ok(r.map(|(q, c, cur, n)| (q, c, Cur::parse(&cur).unwrap_or(Cur::SYP), n)))
    }

    /// Quantity of an item in a warehouse × 1000.
    pub fn wh_qty(&self, item: &str, wh: &str) -> R<i64> {
        self.int("SELECT COALESCE(SUM(qty),0) FROM stock WHERE item=?1 AND wh=?2", params![item, wh])
    }

    fn change_qty(&self, item: &str, wh: &str, delta: i64) -> R<()> {
        self.conn
            .execute(
                "INSERT INTO stock(item,wh,qty) VALUES(?1,?2,?3) ON CONFLICT(item,wh) DO UPDATE SET qty=qty+excluded.qty",
                params![item, wh, delta],
            )
            .map_err(e)?;
        self.conn.execute("UPDATE items SET qty=qty+?1 WHERE id=?2", params![delta, item]).map_err(e)?;
        Ok(())
    }

    /// حركة مخزون: تغيّر الكمية في المستودع والقيمة في الدفاتر، وتُسجَّل في بطاقة الصنف.
    /// `value`: قيمة ما يدخل أو يخرج (بإشارة الكمية)، وNone = بالمتوسط الحالي فلا يتغيّر.
    /// تعيد القيمة، وعلى المستدعي أن يقيّدها في حساب المخزون.
    #[allow(clippy::too_many_arguments)]
    fn move_stock(&self, env: &Envelope, kind: &str, note: &str, item: &str, wh: &str, delta: i64, value: Option<i64>) -> R<i64> {
        let Some((have, avg, cur, name)) = self.item_row(item)? else { return Ok(0) };
        if delta == 0 {
            return Ok(0);
        }
        let old = self.item_val(item)?;
        let qty = have + delta;
        let unit = value.map(|v| unit_cost(v, delta));
        // آخر كمية تأخذ ما بقي من القيمة، فلا يبقى فرق تقريب على مخزون فارغ
        let v = value.unwrap_or_else(|| if qty == 0 { -old } else { value_m(delta, avg) });
        let (cost, val) = match unit {
            None => (avg, old + v),
            // دخلت بضاعة على مخزون سالب: ما بيع قبل دخولها يُحسب بتكلفتها هي
            Some(u) if have < 0 && delta > 0 => (u, value_m(qty, u)),
            Some(u) => balance(qty, old + v, if have == 0 { u } else { avg }),
        };
        self.set_cost(item, cost, val)?;
        self.log_move(env, kind, note, item, wh, delta, unit, val - old)?;
        let id = format!("{}-{}", env.id, self.conn.last_insert_rowid());
        self.post_diff(env, &id, &env.id, &name, cur, val - old - v)?;
        Ok(v)
    }

    /// الكمية وسطر البطاقة، بلا أثر على التكلفة. `val`: ما غيّرته الحركة من قيمة المخزون
    #[allow(clippy::too_many_arguments)]
    fn log_move(&self, env: &Envelope, kind: &str, note: &str, item: &str, wh: &str, delta: i64, ucost: Option<i64>, val: i64) -> R<()> {
        self.change_qty(item, wh, delta)?;
        self.conn
            .execute(
                "INSERT INTO moves(item,wh,qty,at,rec,ref,by,kind,note,ucost,val) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![item, wh, delta, env.at, env.recorded(), env.id, env.by, kind, note, ucost, val],
            )
            .map_err(e)?;
        Ok(())
    }

    fn item_val(&self, item: &str) -> R<i64> {
        self.int("SELECT val FROM items WHERE id=?1", [item])
    }

    fn set_cost(&self, item: &str, cost_m: i64, val: i64) -> R<()> {
        self.conn.execute("UPDATE items SET cost_m=?1, val=?2 WHERE id=?3", params![cost_m, val, item]).map_err(e)?;
        Ok(())
    }

    /// فرق بين ما قيّده المستند وقيمة المخزون بعده: تكلفة بضاعة بيعت قبل أن تُعرف تكلفتها
    fn post_diff(&self, env: &Envelope, id: &str, doc: &str, name: &str, cur: Cur, diff: i64) -> R<()> {
        self.post_as(env, id, doc, "stock_adjust", &format!("فرق تكلفة: {name}"), vec![l(chart::INVENTORY, cur, diff, None), l(chart::COGS, cur, -diff, None)])
    }

    /// رقم المستند: التالي، أو رقم المستند الذي يحل محله (التعديل يلغي القديم أولاً)
    fn doc_no(&self, env: &Envelope, table: &str, key: &str, replaces: &Option<String>) -> R<i64> {
        if let Some(old) = replaces {
            if let Some(r) = self.row(&format!("SELECT no FROM {table} WHERE id=?1"), [old])? {
                self.apply_void(env, old)?;
                return Ok(r["no"].as_i64().unwrap_or(0));
            }
        }
        self.next_no(key)
    }

    fn mark_quote(&self, env: &Envelope, quote: &Option<String>) -> R<()> {
        if let Some(q) = quote {
            self.conn.execute("UPDATE quotes SET doc=?1 WHERE id=?2", params![env.id, q]).map_err(e)?;
        }
        Ok(())
    }

    /// Applies one operation to the state.
    ///
    /// It must be deterministic: the same log gives the same state on every device. So it reads no clock, no random numbers,
    /// and no setting of this device. After a change here, raise `STATE_VERSION` in `store.rs`.
    pub fn apply(&self, env: &Envelope) -> R<()> {
        let c = &self.conn;
        match &env.op {
            Op::ItemSave { id, name, unit, cur, price, barcode, min_qty, more: m } => {
                let norm = fold(&[name, &m.code, barcode, &m.category, &m.specs].map(|x| x.as_str()).join(" "));
                c.execute(
                    "INSERT INTO items(id,name,unit,cur,price,barcode,min_qty,code,category,pack_unit,pack_factor,pack_barcode,pack_price,price2,price3,expiry,shelf,specs,norm)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, unit=excluded.unit, cur=excluded.cur, price=excluded.price,
                       barcode=excluded.barcode, min_qty=excluded.min_qty, archived=0, code=excluded.code, category=excluded.category,
                       pack_unit=excluded.pack_unit, pack_factor=excluded.pack_factor, pack_barcode=excluded.pack_barcode, pack_price=excluded.pack_price,
                       price2=excluded.price2, price3=excluded.price3, expiry=excluded.expiry, shelf=excluded.shelf, specs=excluded.specs, norm=excluded.norm",
                    params![
                        id, name, unit, cur.code(), price, barcode, min_qty, m.code, m.category, m.pack_unit, m.pack_factor, m.pack_barcode, m.pack_price,
                        m.price2, m.price3, m.expiry, m.shelf, m.specs, norm
                    ],
                )
                .map_err(e)?;
            }
            Op::ItemArchive { id } => {
                c.execute("UPDATE items SET archived=1 WHERE id=?1", [id]).map_err(e)?;
            }
            Op::StockAdd { item, qty, note, cost, wh, opening } => {
                let Some((.., cur, name)) = self.item_row(item)? else { return Ok(()) };
                let kind = if *opening { "stock_open" } else { "stock_adjust" };
                let value = self.move_stock(env, kind, note, item, &wh_of(wh), *qty, cost.map(|x| line_total(*qty, x)))?;
                let other = if *opening { chart::OPENING } else { chart::STOCK_DIFF };
                let memo = if note.is_empty() { name } else { format!("{name} · {note}") };
                self.post(env, kind, &memo, vec![l(chart::INVENTORY, cur, value, None), l(other, cur, -value, None)])?;
            }
            Op::StockSet { item, qty, wh } => {
                let Some((.., name)) = self.item_row(item)? else { return Ok(()) };
                let line = RetLine { item: item.clone(), qty: *qty, idx: None };
                self.stocktake(env, &wh_of(wh), &[line], &format!("جرد: {name}"), "جرد")?;
            }
            Op::Stocktake { wh, lines, note } => {
                let memo = if note.is_empty() { "جرد المستودع".to_string() } else { format!("جرد المستودع · {note}") };
                self.stocktake(env, wh, lines, &memo, note)?;
            }
            Op::StockTransfer { item, from, to, qty } => {
                self.transfer(env, from, to, &[RetLine { item: item.clone(), qty: *qty, idx: None }], "")?;
            }
            Op::StockMove { from, to, lines, note } => self.transfer(env, from, to, lines, note)?,
            Op::PriceChange { pct, category, cost } => {
                let mut jl = vec![];
                if *cost {
                    for it in self.rows("SELECT id,qty,cost_m,val,cur FROM items WHERE archived=0 AND cost_m>0 AND (?1 IS NULL OR category=?1)", [category])? {
                        let n = |k: &str| it[k].as_i64().unwrap_or(0);
                        let new = mul_div(n("cost_m"), 10_000 + pct, 10_000);
                        // المكشوف يبقى بقيمته حتى تدخل بضاعته
                        let val = if n("qty") > 0 { value_m(n("qty"), new) } else { n("val") };
                        self.set_cost(it["id"].as_str().unwrap_or_default(), new, val)?;
                        let cur = Cur::parse(it["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
                        let diff = val - n("val");
                        jl.extend([l(chart::INVENTORY, cur, diff, None), l(chart::REVALUATION, cur, -diff, None)]);
                    }
                }
                let f = |k: &str| format!("{k}=({k}*(10000+?1)+5000)/10000");
                c.execute(
                    &format!("UPDATE items SET {},{},{},{} WHERE archived=0 AND (?2 IS NULL OR category=?2)", f("price"), f("price2"), f("price3"), f("pack_price")),
                    params![pct, category],
                )
                .map_err(e)?;
                self.post(env, "revalue", "تغيير تكلفة المخزون", jl)?;
            }
            Op::WarehouseSave { id, name, branch } => {
                c.execute(
                    "INSERT INTO warehouses(id,name,branch) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET name=excluded.name, branch=excluded.branch",
                    params![id, name, branch],
                )
                .map_err(e)?;
            }
            Op::WarehouseDelete { id } => {
                c.execute("DELETE FROM warehouses WHERE id=?1 AND id<>'main' AND NOT EXISTS(SELECT 1 FROM stock WHERE wh=?1 AND qty<>0)", [id]).map_err(e)?;
            }
            Op::RecipeSave { id, item, qty, parts, note } => {
                c.execute(
                    "INSERT INTO recipes(id,item,qty,parts,note) VALUES(?1,?2,?3,?4,?5)
                     ON CONFLICT(id) DO UPDATE SET item=excluded.item, qty=excluded.qty, parts=excluded.parts, note=excluded.note, archived=0",
                    params![id, item, qty, json!(parts).to_string(), note],
                )
                .map_err(e)?;
            }
            Op::RecipeArchive { id } => {
                c.execute("UPDATE recipes SET archived=1 WHERE id=?1", [id]).map_err(e)?;
            }
            Op::Assemble { item, qty, parts, wh, reverse, rate, rates, note, .. } => {
                let rates = if rates.0.is_empty() { Rates::syp(*rate) } else { rates.clone() };
                self.assemble(env, item, *qty, parts, &wh_of(wh), *reverse, &rates, note)?
            }
            Op::CustomerSave { id, name, phone, kind, more: m } => {
                let norm = fold(&[name, phone, &m.address, &m.group].map(|x| x.as_str()).join(" "));
                c.execute(
                    "INSERT INTO customers(id,name,phone,kind,created,address,grp,lim,lim_cur,tier,rep,acc_cur,note,norm) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, phone=excluded.phone, kind=excluded.kind, archived=0, address=excluded.address, grp=excluded.grp,
                       lim=excluded.lim, lim_cur=excluded.lim_cur, tier=excluded.tier, rep=excluded.rep, acc_cur=excluded.acc_cur, note=excluded.note, norm=excluded.norm",
                    params![id, name, phone, kind.code(), env.at, m.address, m.group, m.limit, m.limit_cur, m.tier.max(1), m.rep, m.cur, m.note, norm],
                )
                .map_err(e)?;
            }
            Op::CustomerArchive { id } => {
                c.execute("UPDATE customers SET archived=1 WHERE id=?1", [id]).map_err(e)?;
            }
            Op::Sale { customer, debt, lines, cash, wh, terms } => {
                let w = wh_of(wh);
                let no = self.doc_no(env, "sales", "sale_no", &terms.replaces)?;
                let memo = format!("فاتورة بيع {no}");
                let (sub, totals, net) = nets(lines, terms);
                let total = doc_total(lines, terms);
                let mut stored = vec![];
                let mut cost = Sums::default();
                for (i, ln) in lines.iter().enumerate() {
                    let unit = self.item_row(&ln.item)?.map(|x| x.1).unwrap_or(0);
                    let cv = -self.move_stock(env, "sale", &memo, &ln.item, &w, -ln.qty, None)?;
                    cost[ln.cur] += cv;
                    c.execute("UPDATE items SET last_sale=MAX(COALESCE(last_sale,0),?1) WHERE id=?2", params![env.at, ln.item]).map_err(e)?;
                    stored.push(stored_line(ln, totals[i], net[i], unit, cv));
                }
                let party = customer.as_deref();
                let st = self.settle(&total, &terms.pay, *debt, party, chart::RECEIVABLE, cash, 1)?;
                c.execute(
                    "INSERT OR IGNORE INTO sales(id,no,at,rec,by,who,rep,customer,debt,total,paid,costs,lines,terms,cash,wh)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",
                    params![
                        env.id, no, env.at, env.recorded(), env.by, env.who(), terms.rep.as_ref().or(env.staff.as_ref()), customer, st.credit as i64, json!(total).to_string(),
                        json!(st.paid).to_string(), json!(cost).to_string(), json!(stored).to_string(), json!(terms).to_string(), cash, w
                    ],
                )
                .map_err(e)?;
                self.mark_quote(env, &terms.quote)?;
                let mut jl = st.legs;
                for cur in curs_of(&[&sub, &terms.disc, &terms.tax, &terms.ship, &cost]) {
                    jl.extend([
                        l(chart::SALES, cur, -sub[cur], None),
                        l(chart::DISCOUNTS, cur, terms.disc[cur], None),
                        l(chart::TAX, cur, -terms.tax[cur], None),
                        l(chart::SHIPPING, cur, -terms.ship[cur], None),
                        l(chart::COGS, cur, cost[cur], None),
                        l(chart::INVENTORY, cur, -cost[cur], None),
                    ]);
                }
                self.post(env, "sale", &memo, jl)?;
            }
            Op::SaleReturn { sale, lines, cash, credit } => self.apply_return(env, sale, lines, cash, *credit, true)?,
            Op::PurchaseReturn { purchase, lines, cash, credit } => self.apply_return(env, purchase, lines, cash, *credit, false)?,
            Op::FreeReturn { sale, party, credit, lines, cash, wh, terms } => self.free_return(env, *sale, party, *credit, lines, cash, &wh_of(wh), terms)?,
            Op::Purchase { vendor, credit, lines, cash, wh, note, terms } => {
                let w = wh_of(wh);
                let no = self.doc_no(env, "purchases", "purchase_no", &terms.replaces)?;
                let memo = format!("فاتورة شراء {no}{}", if note.is_empty() { String::new() } else { format!(" · {note}") });
                let (sub, totals, net) = nets(lines, terms);
                let total = doc_total(lines, terms);
                // النقل والإضافات توزَّع على تكلفة الأصناف
                let mut landed = net.clone();
                for cur in line_curs(lines) {
                    let at: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].cur == cur).collect();
                    let w: Vec<i64> = at.iter().map(|i| net[*i]).collect();
                    for (i, x) in at.iter().zip(spread(terms.ship[cur], &w)) {
                        landed[*i] += x;
                    }
                }
                let mut stored = vec![];
                for (i, ln) in lines.iter().enumerate() {
                    let unit = unit_cost(landed[i], ln.qty);
                    self.move_stock(env, "purchase", &memo, &ln.item, &w, ln.qty, Some(landed[i]))?;
                    stored.push(stored_line(ln, totals[i], net[i], unit, landed[i]));
                }
                let party = vendor.as_deref();
                let st = self.settle(&total, &terms.pay, *credit, party, chart::PAYABLE, cash, -1)?;
                c.execute(
                    "INSERT OR IGNORE INTO purchases(id,no,at,rec,by,who,vendor,credit,total,paid,lines,terms,cash,wh,note)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                    params![
                        env.id, no, env.at, env.recorded(), env.by, env.who(), vendor, st.credit as i64, json!(total).to_string(), json!(st.paid).to_string(),
                        json!(stored).to_string(), json!(terms).to_string(), cash, w, note
                    ],
                )
                .map_err(e)?;
                self.mark_quote(env, &terms.quote)?;
                let mut jl = st.legs;
                for cur in curs_of(&[&sub, &terms.disc, &terms.tax, &terms.ship]) {
                    // عملة ليس فيها أصناف: النقل وحده مصروف
                    let ship = if lines.iter().any(|x| x.cur == cur) { chart::INVENTORY } else { "5105" };
                    jl.extend([
                        l(chart::INVENTORY, cur, sub[cur] - terms.disc[cur], None),
                        l(ship, cur, terms.ship[cur], None),
                        l(chart::TAX, cur, terms.tax[cur], None),
                    ]);
                }
                self.post(env, "purchase", &memo, jl)?;
            }
            Op::Quote { id, order, party, name, lines, terms, valid } => {
                let total = doc_total(lines, terms);
                let old = self.row("SELECT no FROM quotes WHERE id=?1", [id])?.and_then(|r| r["no"].as_i64());
                let no = match old {
                    Some(n) => n,
                    None => self.next_no(if *order { "order_no" } else { "quote_no" })?,
                };
                let (_, totals, net) = nets(lines, terms);
                let stored: Vec<Value> = lines.iter().enumerate().map(|(i, x)| stored_line(x, totals[i], net[i], 0, 0)).collect();
                c.execute(
                    "INSERT INTO quotes(id,no,ord,at,by,who,party,name,total,lines,terms,valid) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                     ON CONFLICT(id) DO UPDATE SET at=excluded.at, party=excluded.party, name=excluded.name, total=excluded.total,
                       lines=excluded.lines, terms=excluded.terms, valid=excluded.valid",
                    params![id, no, *order as i64, env.at, env.by, env.who(), party, name, json!(total).to_string(), json!(stored).to_string(), json!(terms).to_string(), valid],
                )
                .map_err(e)?;
            }
            Op::QuoteCancel { id } => {
                c.execute("UPDATE quotes SET cancelled=1 WHERE id=?1", [id]).map_err(e)?;
            }
            Op::Payment { customer, cur, amount, note, cash, pays, inst, back } => {
                let kind = if *back { "payment_back" } else { "payment" };
                self.party_payment(env, kind, chart::RECEIVABLE, customer, *cur, *amount, note, cash, pays, inst, if *back { -1 } else { 1 })?;
            }
            Op::VendorPayment { vendor, cur, amount, note, cash, pays, inst, back } => {
                let kind = if *back { "vendor_back" } else { "vendor_payment" };
                self.party_payment(env, kind, chart::PAYABLE, vendor, *cur, *amount, note, cash, pays, inst, if *back { 1 } else { -1 })?;
            }
            Op::CheckAdd { id, incoming, party, cur, amount, no, bank, due, note } => {
                c.execute(
                    "INSERT OR IGNORE INTO checks(id,op,no,incoming,party,cur,amount,bank,due,note,at,by) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                    params![id, env.id, no, *incoming as i64, party, cur.code(), amount, bank, due, note, env.at, env.by],
                )
                .map_err(e)?;
                let memo = format!("شيك {no}{}", if bank.is_empty() { String::new() } else { format!(" · {bank}") });
                if *incoming {
                    self.post(env, "check_in", &memo, vec![l(chart::CHECKS_IN, *cur, *amount, None), l(chart::RECEIVABLE, *cur, -amount, Some(party))])?;
                } else {
                    self.post(env, "check_out", &memo, vec![l(chart::PAYABLE, *cur, *amount, Some(party)), l(chart::CHECKS_OUT, *cur, -amount, None)])?;
                }
            }
            Op::CheckAct { check, act, cash, party } => self.check_act(env, check, act, cash, party)?,
            Op::ShiftOpen { id, open, note } => {
                if self.int("SELECT COUNT(*) FROM shifts WHERE who=?1 AND closed IS NULL", [env.who()])? == 0 {
                    let no = self.next_no("shift_no")?;
                    c.execute(
                        "INSERT OR IGNORE INTO shifts(id,no,who,by,opened,open,note) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                        params![id, no, env.who(), env.by, env.recorded(), json!(open).to_string(), note],
                    )
                    .map_err(e)?;
                }
            }
            Op::ShiftClose { id, counted, note } => {
                // المتوقع في الدرج يُثبَّت عند الإغلاق، فلا يغيّره إلغاء لاحق
                if let Some(x) = self.row("SELECT who, opened, open FROM shifts WHERE id=?1 AND closed IS NULL", [id])? {
                    let moves = crate::views::drawer(self, x["who"].as_str().unwrap_or_default(), x["opened"].as_i64().unwrap_or(0), env.recorded())?;
                    let exp = moves.iter().fold(Sums::of(&x["open"]), |a, m| a.add(&Sums::of(&m["total"])));
                    c.execute(
                        "UPDATE shifts SET closed=?1, counted=?2, close_note=?3, exp=?5 WHERE id=?4",
                        params![env.recorded(), json!(counted).to_string(), note, id, json!(exp).to_string()],
                    )
                    .map_err(e)?;
                }
            }
            Op::Debt { customer, cur, amount, note } => {
                self.post(env, "debt", note, vec![l(chart::RECEIVABLE, *cur, *amount, Some(customer)), l(chart::OPENING, *cur, -amount, None)])?;
            }
            Op::VendorDebt { vendor, cur, amount, note } => {
                self.post(env, "vendor_debt", note, vec![l(chart::OPENING, *cur, *amount, None), l(chart::PAYABLE, *cur, -amount, Some(vendor))])?;
            }
            Op::Expense { account, cur, amount, note, cash } => {
                self.post(env, if account.starts_with('3') { "cash_out" } else { "expense" }, note, vec![l(account, *cur, *amount, None), l(&self.cash_of(cash, *cur)?, *cur, -amount, None)])?;
            }
            Op::Income { account, cur, amount, note, cash } => {
                self.post(env, if account.starts_with('3') { "cash_in" } else { "income" }, note, vec![l(&self.cash_of(cash, *cur)?, *cur, *amount, None), l(account, *cur, -amount, None)])?;
            }
            Op::Transfer { from, to, cur, amount, note } => {
                self.post(env, "transfer", note, vec![l(to, *cur, *amount, None), l(from, *cur, -amount, None)])?;
            }
            Op::Exchange { from, from_cur, from_amount, to, to_cur, to_amount, note } => {
                self.post(env, "exchange", note, vec![
                    l(to, *to_cur, *to_amount, None),
                    l(chart::EXCHANGE, *to_cur, -to_amount, None),
                    l(chart::EXCHANGE, *from_cur, *from_amount, None),
                    l(from, *from_cur, -from_amount, None),
                ])?;
            }
            Op::Journal { memo, lines } => {
                let jl = lines.iter().map(|x| (x.account.clone(), x.cur, x.amount, x.party.clone())).collect();
                self.post(env, "journal", memo, jl)?;
            }
            Op::AccountSave { id, name, kind, parent, is_box, bank, cur, fixed } => {
                c.execute(
                    "INSERT INTO accounts(id,name,kind,parent,is_box,bank,cur,fixed) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, bank=excluded.bank, fixed=excluded.fixed, closed=0,
                       cur=CASE WHEN system=1 THEN cur ELSE excluded.cur END,
                       kind=CASE WHEN system=1 THEN kind ELSE excluded.kind END,
                       parent=CASE WHEN system=1 THEN parent ELSE excluded.parent END,
                       is_box=CASE WHEN system=1 THEN is_box ELSE excluded.is_box END",
                    params![id, name, kind.code(), parent, *is_box as i64, *bank as i64, cur, *fixed as i64],
                )
                .map_err(e)?;
            }
            Op::AccountDelete { id } => {
                c.execute(
                    "DELETE FROM accounts WHERE id=?1 AND system=0 AND NOT EXISTS(SELECT 1 FROM jlines WHERE account=?1) AND NOT EXISTS(SELECT 1 FROM accounts WHERE parent=?1)",
                    [id],
                )
                .map_err(e)?;
            }
            Op::BoxClose { id, to } => {
                let left = Sums::of(&self.row("SELECT sums(l.cur, l.amount) AS total FROM jlines l JOIN journal j ON j.id=l.jid WHERE j.voided=0 AND l.account=?1", [id])?.unwrap_or_default()["total"]);
                if let Some(to) = to {
                    let name = self.row("SELECT name FROM accounts WHERE id=?1", [id])?.and_then(|a| a["name"].as_str().map(String::from)).unwrap_or_default();
                    let jl = left.iter().flat_map(|(cur, v)| [l(to, cur, v, None), l(id, cur, -v, None)]).collect();
                    self.post(env, "transfer", &format!("رصيد الصندوق المحذوف: {name}"), jl)?;
                }
                c.execute("UPDATE accounts SET closed=1 WHERE id=?1 AND is_box=1", [id]).map_err(e)?;
                c.execute("UPDATE staff SET cash='' WHERE cash=?1", [id]).map_err(e)?;
            }
            Op::CurrencySave { code, name, symbol, rate, per, auto } => {
                let per = if *per > 0 { *per } else { mul_div(1_000_000, 1_000_000, *rate) };
                c.execute("INSERT OR REPLACE INTO currencies(code,name,symbol,per,auto) VALUES(?1,?2,?3,?4,?5)", params![code, name, symbol, per, *auto as i64]).map_err(e)?;
                self.log_rate(code, env.at, per)?;
            }
            Op::RatesUpdate { rates } => {
                for (cur, per) in &rates.0 {
                    if c.execute("UPDATE currencies SET per=?1 WHERE code=?2 AND auto=1", params![per, cur.code()]).map_err(e)? > 0 {
                        self.log_rate(cur.code(), env.at, *per)?;
                    }
                }
            }
            Op::CurrencyDelete { code } => {
                c.execute("DELETE FROM currencies WHERE code=?1", [code]).map_err(e)?;
            }
            Op::InstallmentPlan { id, customer, cur, total, count, first_due, note, payable, every, doc } => {
                c.execute(
                    "INSERT OR REPLACE INTO installments(id,customer,cur,total,count,first_due,note,at,payable,every,doc) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                    params![id, customer, cur.code(), total, count, first_due, note, env.at, *payable as i64, every, doc],
                )
                .map_err(e)?;
            }
            Op::InstallmentEdit { plan, n, due, note } => {
                c.execute("INSERT OR REPLACE INTO inst_edits(plan,n,due,note) VALUES(?1,?2,?3,?4)", params![plan, n, due, note]).map_err(e)?;
            }
            Op::InstallmentCancel { id } => {
                c.execute("UPDATE installments SET cancelled=1 WHERE id=?1", [id]).map_err(e)?;
            }
            Op::StaffSave { id, name, salary, cur, active, more: m } => {
                c.execute(
                    "INSERT INTO staff(id,name,salary,cur,active,manager,pin,perms,commission,wh,cash,phone) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                     ON CONFLICT(id) DO UPDATE SET name=excluded.name, salary=excluded.salary, cur=excluded.cur, active=excluded.active, manager=excluded.manager,
                       pin=excluded.pin, perms=excluded.perms, commission=excluded.commission, wh=excluded.wh, cash=excluded.cash, phone=excluded.phone",
                    params![id, name, salary, cur.code(), *active as i64, m.manager as i64, m.pin, m.perms.join(","), m.commission, m.wh, m.cash, m.phone],
                )
                .map_err(e)?;
            }
            Op::SalaryPay { staff, month, amount, deduct, note, cash } => {
                let cur: Option<String> = c.query_row("SELECT cur FROM staff WHERE id=?1", [staff], |r| r.get(0)).optional().map_err(e)?;
                let Some(cur) = cur.and_then(|x| Cur::parse(&x).ok()) else { return Ok(()) };
                c.execute(
                    "INSERT OR IGNORE INTO payroll(id,staff,month,amount,deduct,at) VALUES(?1,?2,?3,?4,?5,?6)",
                    params![env.id, staff, month, amount, deduct, env.at],
                )
                .map_err(e)?;
                let memo = if note.is_empty() { format!("راتب {month}") } else { format!("راتب {month} · {note}") };
                self.post(env, "salary", &memo, vec![
                    l(chart::SALARIES, cur, *amount, None),
                    l(chart::ADVANCES, cur, -deduct, Some(staff)),
                    l(&self.cash_of(cash, cur)?, cur, -(amount - deduct), None),
                ])?;
            }
            Op::Advance { staff, cur, amount, note, cash } => {
                self.post(env, "advance", note, vec![l(chart::ADVANCES, *cur, *amount, Some(staff)), l(&self.cash_of(cash, *cur)?, *cur, -amount, None)])?;
            }
            Op::AssetEdit { id, name, code, category } => {
                c.execute("UPDATE assets SET name=?1, code=?2, category=?3 WHERE id=?4", params![name, code, category, id]).map_err(e)?;
            }
            Op::AssetBuy { id, name, cur, cost, salvage, life_months, cash, vendor, code, category } => {
                c.execute(
                    "INSERT OR IGNORE INTO assets(id,name,cur,cost,salvage,life,bought_at,code,category) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![id, name, cur.code(), cost, salvage, life_months, env.at, code, category],
                )
                .map_err(e)?;
                let cr = match vendor {
                    Some(v) if !v.is_empty() => l(chart::PAYABLE, *cur, -cost, Some(v)),
                    _ => l(&self.cash_of(cash, *cur)?, *cur, -cost, None),
                };
                self.post(env, "asset_buy", &format!("شراء أصل: {name}"), vec![l(chart::FIXED_ASSETS, *cur, *cost, None), cr])?;
            }
            Op::Depreciate { month } => {
                let assets = self.rows("SELECT id,cur,cost,salvage,life,bought_at FROM assets WHERE disposed=0", [])?;
                let mut jl = vec![];
                for a in assets {
                    let id = a["id"].as_str().unwrap_or_default();
                    let bought = crate::backup::date_string(a["bought_at"].as_i64().unwrap_or(0));
                    if bought[..7] > *month.as_str() {
                        continue;
                    }
                    if self.int("SELECT COUNT(*) FROM depreciation WHERE month=?1 AND asset=?2", params![month, id])? > 0 {
                        continue;
                    }
                    let (cost, salvage, life) = (a["cost"].as_i64().unwrap_or(0), a["salvage"].as_i64().unwrap_or(0), a["life"].as_i64().unwrap_or(1).max(1));
                    let done = self.int("SELECT COALESCE(SUM(amount),0) FROM depreciation WHERE asset=?1", [id])?;
                    let left = (cost - salvage - done).max(0);
                    let amount = ((cost - salvage) / life).min(left);
                    if amount <= 0 {
                        continue;
                    }
                    c.execute("INSERT INTO depreciation(month,asset,amount) VALUES(?1,?2,?3)", params![month, id, amount]).map_err(e)?;
                    let cur = Cur::parse(a["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
                    jl.extend([l(chart::DEPRECIATION, cur, amount, None), l(chart::ACCUM_DEPRECIATION, cur, -amount, None)]);
                }
                self.post(env, "depreciation", &format!("إهلاك {month}"), jl)?;
            }
            Op::AssetDispose { id, amount, cash } => {
                let Some(a) = self.row("SELECT name,cur,cost,disposed FROM assets WHERE id=?1", [id])? else { return Ok(()) };
                if a["disposed"].as_i64() == Some(1) {
                    return Ok(());
                }
                let cur = Cur::parse(a["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
                let cost = a["cost"].as_i64().unwrap_or(0);
                let accum = self.int("SELECT COALESCE(SUM(amount),0) FROM depreciation WHERE asset=?1", [id])?;
                let gain = amount - (cost - accum);
                c.execute("UPDATE assets SET disposed=1 WHERE id=?1", [id]).map_err(e)?;
                let mut jl = vec![
                    l(&self.cash_of(cash, cur)?, cur, *amount, None),
                    l(chart::ACCUM_DEPRECIATION, cur, accum, None),
                    l(chart::FIXED_ASSETS, cur, -cost, None),
                ];
                if gain >= 0 {
                    jl.push(l(chart::OTHER_INCOME, cur, -gain, None));
                } else {
                    jl.push(l(chart::OTHER_EXPENSE, cur, -gain, None));
                }
                self.post(env, "asset_dispose", &format!("بيع أصل: {}", a["name"].as_str().unwrap_or_default()), jl)?;
            }
            Op::Review { target } => {
                c.execute("INSERT OR IGNORE INTO reviewed(target,at) VALUES(?1,?2)", params![target, env.at]).map_err(e)?;
            }
            Op::Void { target } => self.apply_void(env, target)?,
            Op::Settings { shop_name, rate, phone, address, more } => {
                for (k, v) in [("shop_name", shop_name.clone()), ("rate", rate.map(|r| r.to_string())), ("phone", phone.clone()), ("address", address.clone())] {
                    if let Some(v) = v {
                        self.set_setting(k, &v)?;
                    }
                }
                if let Some(r) = rate {
                    self.log_rate(Cur::SYP.code(), env.at, r * 10_000)?;
                }
                for (k, v) in more {
                    self.set_setting(k, v)?;
                }
            }
            Op::Unknown => {}
        }
        Ok(())
    }

    fn log_rate(&self, cur: &str, at: i64, per: i64) -> R<()> {
        self.conn.execute("INSERT OR REPLACE INTO rate_log(cur,at,per) VALUES(?1,?2,?3)", params![cur, at, per]).map(|_| ()).map_err(e)
    }

    /// جرد: يضبط الكميات الفعلية، والفرق إلى حساب فروقات الجرد
    fn stocktake(&self, env: &Envelope, wh: &str, lines: &[RetLine], memo: &str, note: &str) -> R<()> {
        let mut diff = Sums::default();
        for x in lines {
            let Some((.., cur, _)) = self.item_row(&x.item)? else { continue };
            let d = x.qty - self.wh_qty(&x.item, wh)?;
            diff[cur] += self.move_stock(env, "stock_adjust", note, &x.item, wh, d, None)?;
        }
        let jl = diff.iter().flat_map(|(c, v)| [l(chart::INVENTORY, c, v, None), l(chart::STOCK_DIFF, c, -v, None)]).collect();
        self.post(env, "stock_adjust", memo, jl)
    }

    /// مناقلة بين مستودعين: لا تغيّر التكلفة ولا الحسابات
    fn transfer(&self, env: &Envelope, from: &str, to: &str, lines: &[RetLine], note: &str) -> R<()> {
        let no = self.next_no("transfer_no")?;
        let mut stored = vec![];
        for x in lines {
            let Some((.., name)) = self.item_row(&x.item)? else { continue };
            self.log_move(env, "transfer_out", note, &x.item, from, -x.qty, None, 0)?;
            self.log_move(env, "transfer_in", note, &x.item, to, x.qty, None, 0)?;
            stored.push(json!({"item": x.item, "name": name, "qty": x.qty}));
        }
        self.conn
            .execute(
                "INSERT OR IGNORE INTO transfers(id,no,at,by,src,dst,lines,note) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![env.id, no, env.at, env.by, from, to, json!(stored).to_string(), note],
            )
            .map_err(e)?;
        Ok(())
    }

    /// تصنيع: المكوّنات تخرج بمتوسط تكلفتها، والمنتج يدخل بمجموعها. التفكيك عكسه: قيمة المنتج توزَّع على مكوّناته بنسبة تكلفتها.
    #[allow(clippy::too_many_arguments)]
    fn assemble(&self, env: &Envelope, item: &str, qty: i64, parts: &[RetLine], wh: &str, reverse: bool, rates: &Rates, note: &str) -> R<()> {
        let convert = |v: i64, from: Cur, to: Cur| rates.conv(v, from, to).unwrap_or(0);
        let Some((.., cur, name)) = self.item_row(item)? else { return Ok(()) };
        let no = self.next_no("production_no")?;
        let kind = if reverse { "disassemble" } else { "assemble" };
        let memo = format!("{} {no}: {name}", if reverse { "تفكيك" } else { "تصنيع" });
        let mut rows = vec![];
        for p in parts {
            let Some((_, c, pc, n)) = self.item_row(&p.item)? else { continue };
            let v = if reverse { value_m(p.qty, c) } else { -self.move_stock(env, kind, &memo, &p.item, wh, -p.qty, None)? };
            rows.push((p, pc, n, v, convert(v, pc, cur)));
        }
        // قيد بين عملة المكوّن وعملة المنتج عبر حساب التصريف
        let bridge = |jl: &mut Vec<L>, pc: Cur, v: i64, x: i64, sign: i64| {
            jl.push(l(chart::INVENTORY, pc, -sign * v, None));
            if pc != cur {
                jl.push(l(chart::EXCHANGE, pc, sign * v, None));
                jl.push(l(chart::EXCHANGE, cur, -sign * x, None));
            }
        };
        let mut jl = vec![];
        let total;
        if reverse {
            total = -self.move_stock(env, kind, &memo, item, wh, -qty, None)?;
            let shares = spread(total, &rows.iter().map(|r| r.4).collect::<Vec<_>>());
            for ((p, pc, _, _, _), x) in rows.iter().zip(shares) {
                let v = convert(x, cur, *pc);
                self.move_stock(env, kind, &memo, &p.item, wh, p.qty, Some(v))?;
                bridge(&mut jl, *pc, v, x, -1);
            }
            jl.push(l(chart::INVENTORY, cur, -total, None));
        } else {
            total = rows.iter().map(|r| r.4).sum::<i64>();
            for (_, pc, _, v, x) in &rows {
                bridge(&mut jl, *pc, *v, *x, 1);
            }
            self.move_stock(env, kind, &memo, item, wh, qty, Some(total))?;
            jl.push(l(chart::INVENTORY, cur, total, None));
        }
        let stored: Vec<Value> = rows.iter().map(|(p, _, n, _, _)| json!({"item": p.item, "name": n, "qty": p.qty})).collect();
        self.conn
            .execute(
                "INSERT OR IGNORE INTO productions(id,no,at,by,item,qty,reverse,parts,wh,cost,note) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                params![env.id, no, env.at, env.by, item, qty, reverse as i64, json!(stored).to_string(), wh, total, note],
            )
            .map_err(e)?;
        self.post(env, kind, &memo, jl)
    }

    /// قبض من طرف أو دفع له. sign: +1 يدخل الصندوق، −1 يخرج منه
    #[allow(clippy::too_many_arguments)]
    fn party_payment(
        &self, env: &Envelope, kind: &str, acc: &str, party: &str, cur: Cur, amount: i64, note: &str, cash: &Option<String>,
        pays: &Option<(Cur, i64)>, inst: &Option<(String, i64)>, sign: i64,
    ) -> R<()> {
        let (fc, fa) = pays.unwrap_or((cur, amount));
        let fa = if fc == cur { amount } else { fa };
        let mut jl = vec![l(&self.cash_of(cash, cur)?, cur, sign * amount, None), l(acc, fc, -sign * fa, Some(party))];
        if fc != cur {
            jl.extend([l(chart::EXCHANGE, cur, -sign * amount, None), l(chart::EXCHANGE, fc, sign * fa, None)]);
        }
        if let Some((plan, n)) = inst {
            self.conn.execute("INSERT INTO inst_pay(plan,n,ref,amount) VALUES(?1,?2,?3,?4)", params![plan, n, env.id, fa]).map_err(e)?;
        }
        self.post(env, kind, note, jl)
    }

    fn check_act(&self, env: &Envelope, check: &str, act: &str, cash: &Option<String>, party: &Option<String>) -> R<()> {
        let Some(k) = self.row("SELECT * FROM checks WHERE id=?1", [check])? else { return Ok(()) };
        let incoming = k["incoming"].as_i64() == Some(1);
        let status = k["status"].as_str().unwrap_or_default();
        let cur = Cur::parse(k["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
        let amount = k["amount"].as_i64().unwrap_or(0);
        let from = k["party"].as_str();
        let cash = self.cash_of(cash, cur)?;
        let (new, kind, jl, to) = match (act, incoming, status) {
            ("collect", true, "pending") => ("collected", "check_collect", vec![l(&cash, cur, amount, None), l(chart::CHECKS_IN, cur, -amount, None)], None),
            ("collect", false, "pending") => ("collected", "check_paid", vec![l(chart::CHECKS_OUT, cur, amount, None), l(&cash, cur, -amount, None)], None),
            ("endorse", true, "pending") if party.is_some() => {
                ("endorsed", "check_endorse", vec![l(chart::PAYABLE, cur, amount, party.as_deref()), l(chart::CHECKS_IN, cur, -amount, None)], party.clone())
            }
            ("bounce", true, "pending") => ("bounced", "check_bounce", vec![l(chart::RECEIVABLE, cur, amount, from), l(chart::CHECKS_IN, cur, -amount, None)], None),
            ("bounce", false, "pending") => ("bounced", "check_bounce", vec![l(chart::CHECKS_OUT, cur, amount, None), l(chart::PAYABLE, cur, -amount, from)], None),
            // جُيّر لمورد ثم ارتدّ: يعود الدين على صاحبه، وعلينا للمورد
            ("bounce", true, "endorsed") => {
                let to = k["to_party"].as_str().map(String::from);
                ("bounced", "check_bounce", vec![l(chart::RECEIVABLE, cur, amount, from), l(chart::PAYABLE, cur, -amount, to.as_deref())], to)
            }
            _ => return Ok(()),
        };
        self.conn
            .execute("UPDATE checks SET status=?1, act=?2, act_at=?3, to_party=?4 WHERE id=?5", params![new, env.id, env.at, to, check])
            .map_err(e)?;
        self.post(env, kind, &format!("شيك {}", k["no"].as_str().unwrap_or_default()), jl)
    }

    /// مرتجع بلا فاتورة: البضاعة تدخل بمتوسط تكلفتها (من زبون) أو تخرج بسعر المرتجع (إلى مورد)
    #[allow(clippy::too_many_arguments)]
    fn free_return(&self, env: &Envelope, sale: bool, party: &Option<String>, credit: bool, lines: &[Line], cash: &Option<String>, wh: &str, terms: &Terms) -> R<()> {
        let no = self.next_no(if sale { "sale_return_no" } else { "purchase_return_no" })?;
        let kind = if sale { "sale_return" } else { "purchase_return" };
        let memo = format!("{} {no}", if sale { "مرتجع بيع" } else { "مرتجع شراء" });
        let (sub, totals, net) = nets(lines, terms);
        let total = doc_total(lines, terms);
        let mut stored = vec![];
        let mut cost = Sums::default();
        for (i, x) in lines.iter().enumerate() {
            let unit = if sale { self.item_row(&x.item)?.map(|r| r.1).unwrap_or(0) } else { unit_cost(net[i], x.qty) };
            let cv = if sale {
                self.move_stock(env, kind, &memo, &x.item, wh, x.qty, None)?
            } else {
                -self.move_stock(env, kind, &memo, &x.item, wh, -x.qty, Some(-net[i]))?
            };
            cost[x.cur] += cv;
            stored.push(stored_line(x, totals[i], net[i], unit, cv));
        }
        let acc = if sale { chart::RECEIVABLE } else { chart::PAYABLE };
        let st = self.settle(&total, &terms.pay, credit, party.as_deref(), acc, cash, if sale { -1 } else { 1 })?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO returns(id,no,kind,ref,at,rec,by,who,party,credit,total,taxes,lines,terms,wh) VALUES(?1,?2,?3,'',?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    env.id, no, if sale { "sale" } else { "purchase" }, env.at, env.recorded(), env.by, env.who(), party, st.credit as i64, json!(total).to_string(),
                    json!(terms.tax).to_string(), json!(stored).to_string(), json!(terms).to_string(), wh
                ],
            )
            .map_err(e)?;
        let mut jl = st.legs;
        for cur in curs_of(&[&sub, &terms.disc, &terms.tax, &terms.ship, &cost]) {
            if sale {
                jl.extend([
                    l(chart::SALES_RETURNS, cur, sub[cur], None),
                    l(chart::DISCOUNTS, cur, -terms.disc[cur], None),
                    l(chart::TAX, cur, terms.tax[cur], None),
                    l(chart::SHIPPING, cur, terms.ship[cur], None),
                    l(chart::INVENTORY, cur, cost[cur], None),
                    l(chart::COGS, cur, -cost[cur], None),
                ]);
            } else {
                jl.extend([
                    l(chart::INVENTORY, cur, terms.disc[cur] - sub[cur], None),
                    l(chart::TAX, cur, -terms.tax[cur], None),
                    l("5105", cur, -terms.ship[cur], None),
                ]);
            }
        }
        self.post(env, kind, &memo, jl)
    }

    /// مرتجع فاتورة بيع (sale=true) أو شراء: بصافي أسعارها، ولا يتجاوز الكمية المتبقية من كل سطر
    fn apply_return(&self, env: &Envelope, doc: &str, lines: &[RetLine], cash: &Option<String>, credit: Option<bool>, sale: bool) -> R<()> {
        let (table, party_col, credit_col) = if sale { ("sales", "customer", "debt") } else { ("purchases", "vendor", "credit") };
        let Some(d) = self.row(&format!("SELECT no,{party_col} AS party,{credit_col} AS credit,lines,terms,voided,wh FROM {table} WHERE id=?1"), [doc])? else {
            return Ok(());
        };
        if d["voided"].as_i64() == Some(1) {
            return Ok(());
        }
        let wh = d["wh"].as_str().unwrap_or("main").to_string();
        let terms: Terms = serde_json::from_value(d["terms"].clone()).unwrap_or_default();
        let doc_lines = d["lines"].as_array().cloned().unwrap_or_default();
        let kind = if sale { "sale_return" } else { "purchase_return" };
        let memo = format!("مرتجع {} {}", if sale { "فاتورة بيع" } else { "فاتورة شراء" }, d["no"].as_i64().unwrap_or(0));
        let n = |v: &Value, k: &str| v[k].as_i64().unwrap_or(0);
        let mut stored = vec![];
        for rl in lines {
            // السطر برقمه، أو أول سطر بهذا الصنف (الإصدارات الأقدم)
            let idx = match rl.idx {
                Some(i) => i,
                None => doc_lines.iter().position(|x| x["item"] == rl.item.as_str()).map(|i| i as i64).unwrap_or(-1),
            };
            let Some(src) = doc_lines.get(idx as usize).filter(|x| x["item"] == rl.item.as_str()) else { continue };
            let done = self
                .row(
                    "SELECT COALESCE(SUM(qty),0) AS qty, COALESCE(SUM(total),0) AS total, COALESCE(SUM(net),0) AS net, COALESCE(SUM(cv),0) AS cv FROM ret_lines WHERE doc=?1 AND idx=?2 AND voided=0",
                    params![doc, idx],
                )?
                .unwrap_or_default();
            let left = n(src, "qty") - n(&done, "qty");
            let qty = rl.qty.min(left);
            if qty <= 0 {
                continue;
            }
            // آخر دفعة تأخذ الباقي، فلا يبقى فرق تقريب
            let part = |k: &str| if qty == left { n(src, k) - n(&done, k) } else { mul_div(n(src, k), qty, n(src, "qty")) };
            let (total, net, cv) = (part("total"), part("net"), part("cv"));
            // تعود البضاعة بالتكلفة التي خرجت بها
            let sign = if sale { 1 } else { -1 };
            self.move_stock(env, kind, &memo, &rl.item, &wh, sign * qty, Some(sign * cv))?;
            self.conn
                .execute(
                    "INSERT INTO ret_lines(ret,doc,idx,item,qty,total,net,cv) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![env.id, doc, idx, rl.item, qty, total, net, cv],
                )
                .map_err(e)?;
            let packs = if n(src, "packs") > 0 { mul_div(n(src, "packs"), qty, n(src, "qty")) } else { 0 };
            // بعملة الفاتورة: بنسبة الكمية من قيمة السطر
            let bill = serde_json::from_value::<BillLine>(src["bill"].clone()).ok().map(|b| BillLine {
                disc: mul_div(b.disc, qty, n(src, "qty")),
                total: mul_div(b.total, qty, n(src, "qty")),
                ..b
            });
            stored.push(json!({"item": rl.item, "name": src["name"], "qty": qty, "bill": bill, "price": src["price"], "cur": src["cur"], "packs": packs, "unit": src["unit"],
                               "idx": idx, "total": total, "net": net, "cost": src["cost"], "cv": cv}));
        }
        if stored.is_empty() {
            return Ok(());
        }
        let cur = |x: &Value| Cur::parse(x["cur"].as_str().unwrap_or("SYP")).unwrap_or(Cur::SYP);
        let sum = |lines: &[Value], k: &str| {
            let mut out = Sums::default();
            lines.iter().for_each(|x| out[cur(x)] += n(x, k));
            out
        };
        let (gross, net, cv) = (sum(&stored, "total"), sum(&stored, "net"), sum(&stored, "cv"));
        // الضريبة بنسبة الصافي المرتجع، وآخر مرتجع يأخذ الباقي منها
        let doc_net = sum(&doc_lines, "net");
        let before = Sums::of(&self.row("SELECT sums_add(taxes, 1) AS taxes FROM returns WHERE ref=?1 AND voided=0", [doc])?.unwrap_or_default()["taxes"]);
        let mut done_net = Sums::default();
        for r in self.rows("SELECT idx, net FROM ret_lines WHERE doc=?1 AND voided=0", [doc])? {
            if let Some(x) = doc_lines.get(n(&r, "idx") as usize) {
                done_net[cur(x)] += n(&r, "net");
            }
        }
        let mut tax = Sums::default();
        for (c, t) in terms.tax.iter() {
            tax[c] = if done_net[c] == doc_net[c] { t - before[c] } else { mul_div(t, net[c], doc_net[c]) };
        }
        let total = net.clone().add(&tax);
        let party = d["party"].as_str();
        let on_credit = credit.unwrap_or(d["credit"].as_i64() == Some(1)) && party.is_some();
        let acc = if sale { chart::RECEIVABLE } else { chart::PAYABLE };
        let pays = mirror(&terms, &total, on_credit);
        let st = self.settle(&total, &pays, on_credit, party, acc, cash, if sale { -1 } else { 1 })?;
        let ret_terms = Terms { bill: ret_bill(&terms, &stored, &total, &pays), pay: pays, ..Default::default() };
        let no = self.next_no(if sale { "sale_return_no" } else { "purchase_return_no" })?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO returns(id,no,kind,ref,at,rec,by,who,party,credit,total,taxes,lines,terms,wh) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
                params![
                    env.id, no, if sale { "sale" } else { "purchase" }, doc, env.at, env.recorded(), env.by, env.who(), party, on_credit as i64, json!(total).to_string(), json!(tax).to_string(),
                    json!(stored).to_string(), json!(ret_terms).to_string(), wh
                ],
            )
            .map_err(e)?;
        let mut jl = st.legs;
        for cur in curs_of(&[&gross, &net, &tax, &cv]) {
            if sale {
                jl.extend([
                    l(chart::SALES_RETURNS, cur, gross[cur], None),
                    l(chart::DISCOUNTS, cur, net[cur] - gross[cur], None),
                    l(chart::TAX, cur, tax[cur], None),
                    l(chart::INVENTORY, cur, cv[cur], None),
                    l(chart::COGS, cur, -cv[cur], None),
                ]);
            } else {
                // حصة النقل من تكلفة المرتجع لا يردّها المورد
                jl.extend([l(chart::INVENTORY, cur, -cv[cur], None), l(chart::STOCK_DIFF, cur, cv[cur] - net[cur], None), l(chart::TAX, cur, -tax[cur], None)]);
            }
        }
        self.post(env, kind, &memo, jl)
    }

    /// إلغاء مستند: يُلغى قيده ويُعكس أثره على المخزون. الإلغاء مرة واحدة فقط.
    fn apply_void(&self, env: &Envelope, target: &str) -> R<()> {
        if self.is_voided(target) {
            return Ok(());
        }
        let Some(orig) = self.op(target)? else { return Ok(()) };
        if !orig.op.voidable() {
            return Ok(());
        }
        let c = &self.conn;
        c.execute("INSERT INTO voided(target) VALUES(?1)", [target]).map_err(e)?;
        c.execute("UPDATE journal SET voided=1 WHERE ref=?1", [target]).map_err(e)?;
        // تعود الكمية بالقيمة التي دخلت أو خرجت بها، لا بالمتوسط الحالي
        for m in self.rows("SELECT item, SUM(qty) AS qty, SUM(val) AS val FROM moves WHERE ref=?1 AND voided=0 GROUP BY item HAVING SUM(qty)<>0 OR SUM(val)<>0 ORDER BY MIN(rowid)", [target])? {
            let item = m["item"].as_str().unwrap_or_default();
            let Some((have, avg, cur, name)) = self.item_row(item)? else { continue };
            let back = self.item_val(item)? - m["val"].as_i64().unwrap_or(0);
            let (cost, val) = balance(have - m["qty"].as_i64().unwrap_or(0), back, avg);
            self.set_cost(item, cost, val)?;
            let id = format!("{target}-{item}");
            self.post_diff(env, &id, &id, &name, cur, val - back)?;
        }
        for m in self.rows("SELECT item, wh, qty FROM moves WHERE ref=?1 AND voided=0 ORDER BY rowid", [target])? {
            self.change_qty(m["item"].as_str().unwrap_or_default(), m["wh"].as_str().unwrap_or("main"), -m["qty"].as_i64().unwrap_or(0))?;
        }
        c.execute("UPDATE moves SET voided=1 WHERE ref=?1", [target]).map_err(e)?;
        c.execute("DELETE FROM inst_pay WHERE ref=?1", [target]).map_err(e)?;
        let mark = |table: &str| c.execute(&format!("UPDATE {table} SET voided=1 WHERE id=?1"), [target]).map_err(e);
        match &orig.op {
            Op::Sale { .. } | Op::Purchase { .. } => {
                mark(if matches!(orig.op, Op::Sale { .. }) { "sales" } else { "purchases" })?;
                c.execute("UPDATE quotes SET doc=NULL WHERE doc=?1", [target]).map_err(e)?; // يعود العرض مفتوحاً
                c.execute("UPDATE installments SET cancelled=1 WHERE doc=?1", [target]).map_err(e)?;
            }
            Op::SaleReturn { .. } | Op::PurchaseReturn { .. } | Op::FreeReturn { .. } => {
                mark("returns")?;
                c.execute("UPDATE ret_lines SET voided=1 WHERE ret=?1", [target]).map_err(e)?;
            }
            Op::StockTransfer { .. } | Op::StockMove { .. } => {
                mark("transfers")?;
            }
            Op::Assemble { .. } => {
                mark("productions")?;
            }
            Op::SalaryPay { .. } => {
                mark("payroll")?;
            }
            Op::CheckAdd { .. } => {
                c.execute("UPDATE checks SET status='void' WHERE op=?1", [target]).map_err(e)?;
            }
            Op::CheckAct { act, .. } => {
                // يعود الشيك كما كان قبل هذه الخطوة
                let back = if act == "bounce" { "CASE WHEN to_party IS NULL THEN 'pending' ELSE 'endorsed' END" } else { "'pending'" };
                let to = if act == "bounce" { "to_party" } else { "NULL" };
                c.execute(&format!("UPDATE checks SET status={back}, act=NULL, act_at=NULL, to_party={to} WHERE act=?1"), [target]).map_err(e)?;
            }
            _ => {}
        }
        Ok(())
    }
}
