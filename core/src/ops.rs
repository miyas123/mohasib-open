//! Operations: the only thing that is stored, synced and backed up. All numbers are integers.
//! Fields added later have defaults, so logs of older versions still open.
//!
//! العمليات: كل تغيير على البيانات عملية تُسجَّل مرة واحدة ولا تُعدَّل.
//! الحالة (الأصناف، الزبائن، الديون، المخزون) تُبنى بتطبيق العمليات بترتيب جهاز المدير.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A currency by its ISO code (`SYP`, `USD`, `TRY`...).
///
/// عملة برمزها الدولي (SYP، USD، TRY...)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cur([u8; 3]);

impl Cur {
    /// Syrian pound.
    pub const SYP: Cur = Cur(*b"SYP");
    /// US dollar: every other rate is relative to it.
    pub const USD: Cur = Cur(*b"USD");

    /// The three-letter code.
    pub fn code(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("SYP")
    }
    /// Reads a code of three capital letters. It does not check that the shop uses the currency.
    pub fn parse(s: &str) -> Result<Cur, String> {
        match s.as_bytes() {
            [a, b, c] if s.bytes().all(|x| x.is_ascii_uppercase()) => Ok(Cur([*a, *b, *c])),
            _ => Err("اختر العملة".into()),
        }
    }
}

impl std::fmt::Debug for Cur {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl Serialize for Cur {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for Cur {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Cur, D::Error> {
        Cur::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Amounts in several currencies, each with its own total. Written as `{"SYP": 100, "USD": 5}` without zeros.
///
/// مبالغ بعدة عملات: لكل عملة مجموعها وحدها. تُكتب {"SYP":..,"USD":..} بلا الأصفار،
/// وتُقرأ أيضاً من صيغة الإصدارات قبل 2.4: [ليرة، دولار].
#[derive(Clone, Debug, Default)]
pub struct Sums(BTreeMap<Cur, i64>);

impl Sums {
    /// An amount in one currency.
    pub fn one(cur: Cur, v: i64) -> Sums {
        Sums(BTreeMap::from([(cur, v)]))
    }
    /// The currencies that have an amount, with it.
    ///
    /// العملات التي فيها مبلغ
    pub fn iter(&self) -> impl Iterator<Item = (Cur, i64)> + '_ {
        self.0.iter().filter(|x| *x.1 != 0).map(|(c, v)| (*c, *v))
    }
    /// The currencies that have an amount.
    pub fn curs(&self) -> Vec<Cur> {
        self.iter().map(|x| x.0).collect()
    }
    /// Whether every amount is zero.
    pub fn is_zero(&self) -> bool {
        self.iter().next().is_none()
    }
    /// Applies `f` to each amount.
    pub fn map(&self, f: impl Fn(i64) -> i64) -> Sums {
        Sums(self.0.iter().map(|(c, v)| (*c, f(*v))).collect())
    }
    /// Adds currency by currency.
    pub fn add(mut self, o: &Sums) -> Sums {
        o.iter().for_each(|(c, v)| self[c] += v);
        self
    }
    /// Subtracts currency by currency.
    pub fn sub(self, o: &Sums) -> Sums {
        self.add(&o.map(|v| -v))
    }
    /// Reads a JSON field; missing or invalid is zero.
    ///
    /// من حقل JSON (الغائب والتالف = صفر)
    pub fn of(v: &serde_json::Value) -> Sums {
        Sums::deserialize(v).unwrap_or_default()
    }
}

impl std::ops::Index<Cur> for Sums {
    type Output = i64;
    fn index(&self, c: Cur) -> &i64 {
        self.0.get(&c).unwrap_or(&0)
    }
}

impl std::ops::IndexMut<Cur> for Sums {
    fn index_mut(&mut self, c: Cur) -> &mut i64 {
        self.0.entry(c).or_default()
    }
}

impl PartialEq for Sums {
    fn eq(&self, o: &Sums) -> bool {
        self.iter().eq(o.iter())
    }
}

impl Serialize for Sums {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.iter())
    }
}

impl<'de> Deserialize<'de> for Sums {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Sums, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Any {
            Old([i64; 2]),
            New(BTreeMap<String, i64>),
        }
        Ok(Sums(match Any::deserialize(d)? {
            Any::Old([s, u]) => BTreeMap::from([(Cur::SYP, s), (Cur::USD, u)]),
            Any::New(m) => m.into_iter().map(|(c, v)| Cur::parse(&c).map(|c| (c, v))).collect::<Result<_, _>>().map_err(serde::de::Error::custom)?,
        }))
    }
}

/// Units of each currency for one dollar × 1,000,000.
///
/// كم وحدة من كل عملة تساوي دولاراً واحداً ×1000000
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Rates(pub BTreeMap<Cur, i64>);

impl Rates {
    /// Rates with the pound only, from the setting (pounds for one dollar × 100).
    ///
    /// سعر الدولار بالليرة ×100، كما تحفظه الإعدادات
    pub fn syp(rate: i64) -> Rates {
        Rates::default().with(Cur::SYP, rate * 10_000)
    }
    /// Adds or replaces the rate of a currency.
    pub fn with(mut self, cur: Cur, per: i64) -> Rates {
        self.0.insert(cur, per);
        self
    }
    /// Units for one dollar × 1,000,000; 0 when unknown.
    pub fn per(&self, cur: Cur) -> i64 {
        if cur == Cur::USD { 1_000_000 } else { self.0.get(&cur).copied().unwrap_or(0) }
    }
    /// Converts an amount through the dollar, or `None` when a rate is unknown.
    ///
    /// تحويل مبلغ بين عملتين عبر الدولار (None: سعر إحداهما غير معروف)
    pub fn conv(&self, amount: i64, from: Cur, to: Cur) -> Option<i64> {
        if from == to || amount == 0 {
            return Some(amount);
        }
        let (a, b) = (self.per(from), self.per(to));
        (a > 0 && b > 0).then(|| crate::money::mul_div(amount, b, a))
    }
    /// Like [`Rates::conv`], with an error text for the user.
    ///
    /// كما هو conv، مع رسالة للمستخدم
    pub fn need(&self, amount: i64, from: Cur, to: Cur) -> Result<i64, String> {
        self.conv(amount, from, to).ok_or_else(|| {
            let c = if self.per(from) > 0 { to } else { from };
            if c == Cur::SYP { "اكتب سعر الدولار أولاً من الإعدادات".into() } else { format!("اكتب سعر {} أولاً من صفحة العملات", crate::currencies::name(c)) }
        })
    }
    /// All amounts in one currency, leaving out those without a rate: for sorting only, never for accounts.
    ///
    /// كل المبالغ بعملة واحدة (ما لا سعر له يُهمل: للترتيب فقط)
    pub fn all(&self, s: &Sums, to: Cur) -> i64 {
        s.iter().filter_map(|(c, v)| self.conv(v, c, to)).sum()
    }
}

/// A line of an invoice, return or quote.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Line {
    pub item: String,
    pub name: String,
    /// الكمية ×1000
    pub qty: i64,
    /// سعر الوحدة المباعة ×100 (في الشراء: تكلفتها). عند البيع بالعبوة: سعر العبوة
    pub price: i64,
    pub cur: Cur,
    /// بالعبوة (كرتونة، دزينة): عدد العبوات ×1000. صفر = بالوحدة الصغرى
    #[serde(default, skip_serializing_if = "is_default")]
    pub packs: i64,
    /// اسم العبوة
    #[serde(default, skip_serializing_if = "is_default")]
    pub unit: String,
    /// خصم السطر (مبلغ)
    #[serde(default, skip_serializing_if = "is_default")]
    pub disc: i64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub note: String,
    /// قيمة السطر بعد خصمه إن كُتب سعره بعملة الفاتورة (التحويل على القيمة كلها، فلا يضيع فرق تقريب السعر)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// السعر والخصم والقيمة بعملة الفاتورة (Terms::bill)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bill: Option<BillLine>,
}

/// Price, discount and total of a line in the invoice currency.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct BillLine {
    pub price: i64,
    pub disc: i64,
    pub total: i64,
}

/// An invoice in one currency: the figures the customer sees and pays. Entries stay in the currency of each item, and [`Terms::pay`] holds the conversion.
///
/// فاتورة بعملة واحدة: مبالغها كما يراها الزبون ويسدّدها. القيد يبقى بعملة كل صنف، والتحويل في Terms::pay
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bill {
    pub cur: Cur,
    /// كم وحدة من عملتها للدولار ×1000000 عند التسجيل
    pub per: i64,
    pub sub: i64,
    pub disc: i64,
    pub tax: i64,
    pub ship: i64,
    pub total: i64,
}

impl Line {
    /// Value of the line after its discount.
    ///
    /// قيمة السطر بعد خصمه
    pub fn total(&self) -> i64 {
        if let Some(v) = self.amount {
            return v;
        }
        crate::money::line_total(if self.packs > 0 { self.packs } else { self.qty }, self.price) - self.disc
    }
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A line of a return: the price comes from the original document, and `idx` is the line number in it.
/// Transfers, stock counts and recipes use it too, for the item and quantity.
///
/// سطر مرتجع: السعر يؤخذ من الفاتورة الأصلية. `idx` رقم السطر فيها (الإصدارات الأقدم: بالصنف وحده).
/// ويُستخدم أيضاً (الصنف والكمية) في المناقلات والجرد والتصنيع.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RetLine {
    pub item: String,
    pub qty: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idx: Option<i64>,
}

/// Part of a document that was settled: `amount` in `cur` covers `for_amount` of the document in `for_cur`.
/// `credit`: on the party's account and not from a cash box.
///
/// تسديد جزء من مستند: `amount` بعملة `cur` يغطي `for_amount` من عملة المستند `for_cur` (تختلفان عند التحويل بسعر الصرف).
/// `credit`: على حساب الطرف بدل الصندوق.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Pay {
    pub cur: Cur,
    pub amount: i64,
    pub for_cur: Cur,
    pub for_amount: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cash: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub credit: bool,
}

/// Terms of an invoice. Amounts are final, so they are calculated once, when it is recorded.
/// What `pay` does not cover stays on the party's account for a credit document, otherwise it is cash in its own currency.
///
/// شروط الفاتورة: كل المبالغ نهائية لكل عملة فتُحسب مرة واحدة عند التسجيل.
/// ما لا تغطيه `pay`: على حساب الطرف إن كان المستند بالدين، وإلا من الصندوق بعملته.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Terms {
    pub disc: Sums,
    pub tax: Sums,
    /// نسبة الضريبة ×100 (للعرض)
    pub tax_pct: i64,
    /// نقل وإضافات
    pub ship: Sums,
    pub pay: Vec<Pay>,
    /// سعر الدولار عند التسجيل
    pub rate: i64,
    /// الفاتورة بعملة واحدة (فارغ = كل صنف بعملته)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bill: Option<Bill>,
    pub note: String,
    /// المندوب (موظف)
    pub rep: Option<String>,
    /// عرض السعر أو أمر الشراء الذي تحوّل إلى هذه الفاتورة
    pub quote: Option<String>,
    /// تعديل: هذه الفاتورة تحل محل فاتورة سابقة وتأخذ رقمها
    pub replaces: Option<String>,
}

/// More fields of an item.
///
/// بيانات الصنف الإضافية
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ItemMore {
    /// الرمز الداخلي (وخمسة أرقام منه لباركود الميزان)
    pub code: String,
    pub category: String,
    /// العبوة الكبرى: اسمها، وكم وحدة فيها ×1000، وباركودها، وسعرها (صفر = سعر الوحدة × العدد)
    pub pack_unit: String,
    pub pack_factor: i64,
    pub pack_barcode: String,
    pub pack_price: i64,
    /// سعر نصف الجملة وسعر الجملة (صفر = السعر الأعلى منه)
    pub price2: i64,
    pub price3: i64,
    /// تاريخ انتهاء الصلاحية YYYY-MM-DD
    pub expiry: String,
    /// مكانه على الرف
    pub shelf: String,
    pub specs: String,
}

/// More fields of a customer or vendor.
///
/// بيانات الطرف الإضافية
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct PartyMore {
    pub address: String,
    pub group: String,
    /// سقف الدين وعملته (صفر = بلا سقف)
    pub limit: i64,
    pub limit_cur: String,
    /// شريحة السعر: 1 مفرّق، 2 نصف جملة، 3 جملة
    pub tier: i64,
    /// المندوب المسؤول
    pub rep: String,
    /// عملة الحساب: دينه يُسجَّل بها (فارغ = بعملة الفاتورة)
    pub cur: String,
    pub note: String,
}

/// A staff member's account in the program.
///
/// حساب الموظف في البرنامج
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct StaffMore {
    /// مدير: كل الصلاحيات على هذا الجهاز
    pub manager: bool,
    /// رمز الدخول مجزّأً (salt$hash)، فارغ = لا يدخل
    pub pin: String,
    /// الصلاحيات الإضافية (users::PERMS)
    pub perms: Vec<String>,
    /// نسبة العمولة ×100
    pub commission: i64,
    pub wh: String,
    pub cash: String,
    pub phone: String,
}

/// A line of a manual entry: positive is debit, negative is credit.
///
/// سطر قيد يدوي: موجب = مدين، سالب = دائن
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JLine {
    pub account: String,
    pub cur: Cur,
    pub amount: i64,
    #[serde(default)]
    pub party: Option<String>,
}

/// Customer, vendor, or both.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    #[default]
    Customer,
    Vendor,
    Both,
}

impl PartyKind {
    /// The name used in the database and JSON.
    pub fn code(self) -> &'static str {
        match self {
            PartyKind::Customer => "customer",
            PartyKind::Vendor => "vendor",
            PartyKind::Both => "both",
        }
    }
}

/// Kind of an account.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AccKind {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl AccKind {
    /// The name used in the database and JSON.
    pub fn code(self) -> &'static str {
        match self {
            AccKind::Asset => "asset",
            AccKind::Liability => "liability",
            AccKind::Equity => "equity",
            AccKind::Income => "income",
            AccKind::Expense => "expense",
        }
    }
    /// Reads the name used in JSON.
    pub fn parse(s: &str) -> Result<AccKind, String> {
        Ok(match s {
            "asset" => AccKind::Asset,
            "liability" => AccKind::Liability,
            "equity" => AccKind::Equity,
            "income" => AccKind::Income,
            "expense" => AccKind::Expense,
            _ => return Err("نوع الحساب غير صحيح".into()),
        })
    }
}

/// All operations. `cash` is a cash box (empty: the default box of the currency), and `wh` is a warehouse (empty: the main one).
///
/// To add one: add the variant, check it in `sync::validate`, post it in `Store::apply`, and describe it in `reports::describe`.
/// If employees may record it, add it to [`Op::employee_perm`] and to `accept_remote` in `sync.rs`.
///
/// كل العمليات. الحقول الجديدة لها قيم افتراضية فتبقى بيانات الإصدار 2.0 صالحة.
/// cash = حساب الصندوق (فارغ = صندوق العملة الافتراضي)، wh = المستودع (فارغ = الرئيسي).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Op {
    /// Adds or changes an item.
    ItemSave {
        id: String,
        name: String,
        unit: String,
        cur: Cur,
        price: i64,
        #[serde(default)]
        barcode: String,
        /// حد التنبيه للكمية (×1000)
        #[serde(default)]
        min_qty: i64,
        #[serde(default, skip_serializing_if = "is_default")]
        more: ItemMore,
    },
    /// Hides an item and keeps its history.
    ItemArchive { id: String },
    /// Quantity that enters without an invoice: an opening balance at a cost, or an adjustment at average cost.
    ///
    /// إدخال كمية بلا فاتورة: رصيد افتتاحي (opening) بتكلفة، أو تسوية بمتوسط التكلفة
    StockAdd {
        item: String,
        qty: i64,
        note: String,
        #[serde(default)]
        cost: Option<i64>,
        #[serde(default)]
        wh: Option<String>,
        #[serde(default)]
        opening: bool,
    },
    /// Stock count of one item: the real quantity in the warehouse.
    ///
    /// جرد: الكمية الفعلية في المستودع
    StockSet {
        item: String,
        qty: i64,
        #[serde(default)]
        wh: Option<String>,
    },
    /// Moves one item between warehouses.
    StockTransfer { item: String, from: String, to: String, qty: i64 },
    /// Moves several items between two warehouses.
    ///
    /// مناقلة عدة أصناف بين مستودعين
    StockMove { from: String, to: String, lines: Vec<RetLine>, note: String },
    /// Stock count of a warehouse: the real quantities of several items.
    ///
    /// جرد مستودع: الكميات الفعلية لعدة أصناف
    Stocktake { wh: String, lines: Vec<RetLine>, note: String },
    /// Changes prices by a percent × 100, for a category or for all items, and the cost too when asked.
    ///
    /// تغيير الأسعار بنسبة (×100) لفئة أو للكل، ومعها التكلفة إن طُلب
    PriceChange { pct: i64, #[serde(default)] category: Option<String>, cost: bool },
    /// Adds or changes a warehouse.
    WarehouseSave { id: String, name: String, #[serde(default, skip_serializing_if = "is_default")] branch: String },
    /// Deletes a warehouse.
    WarehouseDelete { id: String },
    /// Recipe: parts that make a quantity of an item.
    ///
    /// وصفة تصنيع: مكوّنات تنتج كمية من صنف
    RecipeSave { id: String, item: String, qty: i64, parts: Vec<RetLine>, note: String },
    /// Hides a recipe.
    RecipeArchive { id: String },
    /// Production, or taking apart with `reverse`: `qty` made and `parts` really used.
    ///
    /// تصنيع (أو تفكيك): `qty` المنتج النهائي، و`parts` ما استُهلك فعلاً
    Assemble { recipe: String, item: String, qty: i64, parts: Vec<RetLine>, #[serde(default)] wh: Option<String>, reverse: bool, rate: i64, #[serde(default, skip_serializing_if = "is_default")] rates: Rates, note: String },
    /// Adds or changes a customer or vendor. The name stayed for older logs.
    ///
    /// زبون أو مورد (الاسم بقي CustomerSave للتوافق)
    CustomerSave {
        id: String,
        name: String,
        phone: String,
        #[serde(default)]
        kind: PartyKind,
        #[serde(default, skip_serializing_if = "is_default")]
        more: PartyMore,
    },
    /// Hides a customer or vendor.
    CustomerArchive { id: String },
    /// A sale. Its id is the id of the operation.
    ///
    /// معرّف البيع هو معرّف العملية نفسها
    Sale {
        customer: Option<String>,
        debt: bool,
        lines: Vec<Line>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default)]
        wh: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        terms: Terms,
    },
    /// Return from a sale. `credit`: taken off the account, or paid back in cash; empty means the way the sale was made.
    ///
    /// `credit`: يُخصم من حساب الطرف (صح) أو يُرد نقداً (خطأ). فارغ = كما بيعت الفاتورة
    SaleReturn {
        sale: String,
        lines: Vec<RetLine>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit: Option<bool>,
    },
    /// Return without an original invoice: from a customer (`sale`) or to a vendor.
    ///
    /// مرتجع بلا فاتورة أصلية: من زبون (sale) أو إلى مورد
    FreeReturn {
        sale: bool,
        party: Option<String>,
        credit: bool,
        lines: Vec<Line>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default)]
        wh: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        terms: Terms,
    },
    /// A purchase. Its id is the id of the operation.
    Purchase {
        vendor: Option<String>,
        credit: bool,
        lines: Vec<Line>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default)]
        wh: Option<String>,
        #[serde(default)]
        note: String,
        #[serde(default, skip_serializing_if = "is_default")]
        terms: Terms,
    },
    /// Return to a vendor from a purchase.
    PurchaseReturn {
        purchase: String,
        lines: Vec<RetLine>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit: Option<bool>,
    },
    /// Quote, or purchase order with `order`: it changes neither stock nor accounts until it becomes an invoice.
    ///
    /// عرض سعر (order=false) أو أمر شراء: لا يؤثر على المخزون ولا الحسابات حتى يتحوّل إلى فاتورة
    Quote {
        id: String,
        order: bool,
        party: Option<String>,
        /// اسم مكتوب إن لم يكن الطرف مسجلاً
        name: String,
        lines: Vec<Line>,
        terms: Terms,
        #[serde(default)]
        valid: Option<i64>,
    },
    /// Cancels a quote or an order.
    QuoteCancel { id: String },
    /// Money from a customer. `pays`: it settles this amount of a debt in another currency. `inst`: one installment (plan, number). `back`: money returned to the customer.
    ///
    /// قبض من زبون. `pays`: يسدّد هذا المبلغ من دين بعملة أخرى. `inst`: قسط بعينه (الخطة، الرقم). `back`: رد مبلغ له
    Payment {
        customer: String,
        cur: Cur,
        amount: i64,
        note: String,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pays: Option<(Cur, i64)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inst: Option<(String, i64)>,
        #[serde(default, skip_serializing_if = "is_default")]
        back: bool,
    },
    /// Money to a vendor, with the same fields as `Payment`.
    VendorPayment {
        vendor: String,
        cur: Cur,
        amount: i64,
        note: String,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pays: Option<(Cur, i64)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inst: Option<(String, i64)>,
        #[serde(default, skip_serializing_if = "is_default")]
        back: bool,
    },
    /// A cheque from a customer (`incoming`) or to a vendor.
    ///
    /// شيك وارد من زبون (incoming) أو صادر لمورد
    CheckAdd { id: String, incoming: bool, party: String, cur: Cur, amount: i64, no: String, bank: String, due: i64, note: String },
    /// A step on a cheque. `act`: `collect`, `endorse` to a vendor, or `bounce`.
    ///
    /// act: collect (تحصيل أو صرف)، endorse (تجيير لمورد)، bounce (مرتجع)
    CheckAct { check: String, act: String, #[serde(default)] cash: Option<String>, #[serde(default)] party: Option<String> },
    /// Opens a cash-drawer shift with the money in it.
    ///
    /// وردية: `open` المبلغ في الدرج عند الفتح
    ShiftOpen { id: String, open: Sums, note: String },
    /// Closes a shift with the counted money; the difference is posted.
    ShiftClose { id: String, counted: Sums, note: String },
    /// Opening balance of a customer.
    ///
    /// دين سابق على زبون (رصيد افتتاحي)
    Debt { customer: String, cur: Cur, amount: i64, note: String },
    /// Opening balance of a vendor.
    ///
    /// دين سابق لمورد علينا
    VendorDebt { vendor: String, cur: Cur, amount: i64, note: String },
    /// An expense, or the owner taking money out of a cash box.
    Expense { account: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
    /// Other income, or the owner putting money in a cash box.
    Income { account: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
    /// Money moved from one cash box to another.
    Transfer { from: String, to: String, cur: Cur, amount: i64, note: String },
    /// Currency exchange, from a box in one currency to a box in another.
    ///
    /// تصريف عملة: من صندوق بعملة إلى صندوق بعملة أخرى
    Exchange { from: String, from_cur: Cur, from_amount: i64, to: String, to_cur: Cur, to_amount: i64, note: String },
    /// A manual journal entry.
    Journal { memo: String, lines: Vec<JLine> },
    /// Adds or changes an account or cash box.
    AccountSave {
        id: String,
        name: String,
        kind: AccKind,
        #[serde(default)]
        parent: Option<String>,
        #[serde(default)]
        is_box: bool,
        /// صندوق من نوع بنك
        #[serde(default, skip_serializing_if = "is_default")]
        bank: bool,
        /// عملة الصندوق (فارغ = كل العملات)
        #[serde(default, skip_serializing_if = "is_default")]
        cur: String,
        /// قيمة ما فيه بالعملات الأخرى: ثابتة بسعر يوم التسجيل، أو تتغير مع سعر الدولار
        #[serde(default, skip_serializing_if = "is_default")]
        fixed: bool,
    },
    /// Deletes an account without entries.
    AccountDelete { id: String },
    /// Closes a cash box: its balance moves to `to`, and its history stays.
    ///
    /// حذف صندوق: رصيده يُنقل إلى حساب آخر (`to`: صندوق أو رأس المال)، وحركاته السابقة تبقى
    BoxClose { id: String, #[serde(default)] to: Option<String> },
    /// A currency of the shop. `per`: units for one dollar × 1,000,000. `auto`: the rate follows the internet.
    ///
    /// عملة يعمل بها المحل. `per`: كم وحدة منها للدولار ×1000000. `auto`: مربوطة بالدولار (يتحدّث سعرها تلقائياً).
    /// `rate` صيغة الإصدارات قبل 2.4: كم دولاراً تساوي الوحدة منها ×1000000
    CurrencySave {
        code: String,
        name: String,
        symbol: String,
        #[serde(default)]
        rate: i64,
        #[serde(default)]
        per: i64,
        #[serde(default)]
        auto: bool,
    },
    /// Removes a currency from the shop.
    CurrencyDelete { code: String },
    /// New rates for the currencies that follow the internet.
    ///
    /// أسعار جديدة للعملات المربوطة بالدولار
    RatesUpdate { rates: Rates },
    /// Splits a debt into installments.
    InstallmentPlan {
        id: String,
        customer: String,
        cur: Cur,
        total: i64,
        count: i64,
        first_due: i64,
        note: String,
        /// أقساط علينا لمورد
        #[serde(default, skip_serializing_if = "is_default")]
        payable: bool,
        /// كل كم يوم (صفر = كل شهر)
        #[serde(default, skip_serializing_if = "is_default")]
        every: i64,
        /// الفاتورة التي قُسّطت: إلغاؤها يلغي الخطة
        #[serde(default, skip_serializing_if = "Option::is_none")]
        doc: Option<String>,
    },
    /// Changes the due date or note of one installment.
    InstallmentEdit { plan: String, n: i64, due: i64, note: String },
    /// Cancels a plan; the debt stays.
    InstallmentCancel { id: String },
    /// Adds or changes a staff member.
    StaffSave { id: String, name: String, salary: i64, cur: Cur, active: bool, #[serde(default, skip_serializing_if = "is_default")] more: StaffMore },
    /// Pays a salary for a month; `deduct` is taken off the advances.
    SalaryPay {
        staff: String,
        month: String,
        amount: i64,
        /// يُخصم من السلف
        deduct: i64,
        note: String,
        #[serde(default)]
        cash: Option<String>,
    },
    /// An advance to a staff member.
    Advance { staff: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
    /// Buys a fixed asset.
    AssetBuy {
        id: String,
        name: String,
        cur: Cur,
        cost: i64,
        salvage: i64,
        life_months: i64,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default)]
        vendor: Option<String>,
        #[serde(default, skip_serializing_if = "is_default")]
        code: String,
        #[serde(default, skip_serializing_if = "is_default")]
        category: String,
    },
    /// Changes the name, code and category of an asset.
    AssetEdit { id: String, name: String, code: String, category: String },
    /// Depreciation of all assets for a month (`YYYY-MM`), once per month.
    ///
    /// إهلاك شهر (YYYY-MM) لكل الأصول، مرة واحدة لكل شهر
    Depreciate { month: String },
    /// Sells or drops an asset; the gain or loss is posted.
    AssetDispose { id: String, amount: i64, #[serde(default)] cash: Option<String> },
    /// The manager has reviewed an employee's operation.
    ///
    /// المدير راجع عملية موظف
    Review { target: String },
    /// Voids a document: its effect is reversed and it stays in the log. `target` is the operation id.
    ///
    /// إلغاء مستند (target = معرّف العملية)
    Void { target: String },
    /// Shop settings; only the fields that are present change.
    Settings {
        shop_name: Option<String>,
        rate: Option<i64>,
        #[serde(default)]
        phone: Option<String>,
        #[serde(default)]
        address: Option<String>,
        /// بقية الإعدادات بالاسم (api::SETTINGS)
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        more: BTreeMap<String, String>,
    },
    /// An operation from a newer version: kept in the log, not applied.
    ///
    /// عملية من إصدار أحدث: تُحفظ ولا تُطبَّق
    #[serde(other)]
    Unknown,
}

/// An operation with who recorded it and when. This is what the log holds and what devices exchange.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Envelope {
    pub id: String,
    /// الجهاز الذي أنشأ العملية
    pub dev: String,
    /// اسم من سجّلها
    pub by: String,
    /// تاريخ المستند (ميلي ثانية): وقت التسجيل، أو تاريخ اختاره المدير
    pub at: i64,
    /// وقت التسجيل الفعلي إن اختلف عن تاريخ المستند
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rec: Option<i64>,
    /// الموظف الذي كان داخلاً برمزه
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staff: Option<String>,
    pub op: Op,
}

impl Envelope {
    /// When it was really recorded, whatever the document date.
    ///
    /// وقت التسجيل الفعلي
    pub fn recorded(&self) -> i64 {
        self.rec.unwrap_or(self.at)
    }
    /// Author: the signed-in staff member, otherwise the device.
    ///
    /// صاحب العملية: الموظف الداخل، وإلا الجهاز
    pub fn who(&self) -> &str {
        self.staff.as_deref().unwrap_or(&self.dev)
    }
}

impl Op {
    /// The permission an employee needs for this operation: `Some("")` for every employee, `None` for the manager only.
    ///
    /// الصلاحية التي يحتاجها الموظف لهذه العملية: Some("") = كل موظف، None = المدير وحده.
    pub fn employee_perm(&self) -> Option<&'static str> {
        Some(match self {
            Op::Sale { terms, .. } if terms.replaces.is_some() => "edit",
            Op::Sale { .. } | Op::CustomerSave { .. } | Op::ShiftOpen { .. } | Op::ShiftClose { .. } => "",
            Op::Payment { back: false, .. } => "",
            Op::Quote { order: false, .. } | Op::QuoteCancel { .. } => "",
            Op::Quote { .. } | Op::Purchase { .. } | Op::PurchaseReturn { .. } | Op::FreeReturn { sale: false, .. } => "purchase",
            Op::InstallmentPlan { payable, doc: Some(_), .. } => if *payable { "purchase" } else { "" },
            Op::SaleReturn { .. } | Op::FreeReturn { .. } => "return",
            Op::Expense { .. } => "expense",
            Op::Void { .. } => "delete",
            _ => return None,
        })
    }

    /// What an employee with the permission may void or edit.
    ///
    /// ما يلغيه الموظف أو يعدّله إن مُنح الصلاحية. مستندات الشراء والدفع للمدير وحده
    pub fn staff_voidable(&self) -> bool {
        matches!(self, Op::Sale { .. } | Op::SaleReturn { .. } | Op::Payment { .. } | Op::FreeReturn { sale: true, .. })
    }

    /// Operations that can be voided.
    ///
    /// العمليات التي يمكن إلغاؤها (مستندات مالية)
    pub fn voidable(&self) -> bool {
        matches!(
            self,
            Op::Sale { .. }
                | Op::SaleReturn { .. }
                | Op::Purchase { .. }
                | Op::PurchaseReturn { .. }
                | Op::Payment { .. }
                | Op::VendorPayment { .. }
                | Op::Debt { .. }
                | Op::VendorDebt { .. }
                | Op::Expense { .. }
                | Op::Income { .. }
                | Op::Transfer { .. }
                | Op::Exchange { .. }
                | Op::Journal { .. }
                | Op::SalaryPay { .. }
                | Op::Advance { .. }
                | Op::StockAdd { .. }
                | Op::StockSet { .. }
                | Op::StockTransfer { .. }
                | Op::StockMove { .. }
                | Op::Stocktake { .. }
                | Op::Assemble { .. }
                | Op::FreeReturn { .. }
                | Op::CheckAdd { .. }
                | Op::CheckAct { .. }
        )
    }
}

/// Now, in ms since 1970 (UTC).
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Random bytes from the operating system.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("مصدر العشوائية غير متاح");
    b
}

/// A new random id: 16 bytes in base64url, 22 characters.
///
/// معرّف عشوائي قصير (16 بايت بترميز base64url).
pub fn new_id() -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<16>())
}
