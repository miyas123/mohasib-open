//! العمليات: كل تغيير على البيانات عملية تُسجَّل مرة واحدة ولا تُعدَّل.
//! الحالة (الأصناف، الزبائن، الديون، المخزون) تُبنى بتطبيق العمليات بترتيب جهاز المدير.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// عملة برمزها الدولي (SYP، USD، TRY...)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cur([u8; 3]);

impl Cur {
    pub const SYP: Cur = Cur(*b"SYP");
    pub const USD: Cur = Cur(*b"USD");

    pub fn code(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("SYP")
    }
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

/// مبالغ بعدة عملات: لكل عملة مجموعها وحدها. تُكتب {"SYP":..,"USD":..} بلا الأصفار،
/// وتُقرأ أيضاً من صيغة الإصدارات قبل 2.4: [ليرة، دولار].
#[derive(Clone, Debug, Default)]
pub struct Sums(BTreeMap<Cur, i64>);

impl Sums {
    pub fn one(cur: Cur, v: i64) -> Sums {
        Sums(BTreeMap::from([(cur, v)]))
    }
    /// العملات التي فيها مبلغ
    pub fn iter(&self) -> impl Iterator<Item = (Cur, i64)> + '_ {
        self.0.iter().filter(|x| *x.1 != 0).map(|(c, v)| (*c, *v))
    }
    pub fn curs(&self) -> Vec<Cur> {
        self.iter().map(|x| x.0).collect()
    }
    pub fn is_zero(&self) -> bool {
        self.iter().next().is_none()
    }
    pub fn map(&self, f: impl Fn(i64) -> i64) -> Sums {
        Sums(self.0.iter().map(|(c, v)| (*c, f(*v))).collect())
    }
    pub fn add(mut self, o: &Sums) -> Sums {
        o.iter().for_each(|(c, v)| self[c] += v);
        self
    }
    pub fn sub(self, o: &Sums) -> Sums {
        self.add(&o.map(|v| -v))
    }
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

/// كم وحدة من كل عملة تساوي دولاراً واحداً ×1000000
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Rates(pub BTreeMap<Cur, i64>);

impl Rates {
    /// سعر الدولار بالليرة ×100، كما تحفظه الإعدادات
    pub fn syp(rate: i64) -> Rates {
        Rates::default().with(Cur::SYP, rate * 10_000)
    }
    pub fn with(mut self, cur: Cur, per: i64) -> Rates {
        self.0.insert(cur, per);
        self
    }
    pub fn per(&self, cur: Cur) -> i64 {
        if cur == Cur::USD { 1_000_000 } else { self.0.get(&cur).copied().unwrap_or(0) }
    }
    /// تحويل مبلغ بين عملتين عبر الدولار (None: سعر إحداهما غير معروف)
    pub fn conv(&self, amount: i64, from: Cur, to: Cur) -> Option<i64> {
        if from == to || amount == 0 {
            return Some(amount);
        }
        let (a, b) = (self.per(from), self.per(to));
        (a > 0 && b > 0).then(|| crate::money::mul_div(amount, b, a))
    }
    /// كما هو conv، مع رسالة للمستخدم
    pub fn need(&self, amount: i64, from: Cur, to: Cur) -> Result<i64, String> {
        self.conv(amount, from, to).ok_or_else(|| {
            let c = if self.per(from) > 0 { to } else { from };
            if c == Cur::SYP { "اكتب سعر الدولار أولاً من الإعدادات".into() } else { format!("اكتب سعر {} أولاً من صفحة العملات", crate::currencies::name(c)) }
        })
    }
    /// كل المبالغ بعملة واحدة (ما لا سعر له يُهمل: للترتيب فقط)
    pub fn all(&self, s: &Sums, to: Cur) -> i64 {
        s.iter().filter_map(|(c, v)| self.conv(v, c, to)).sum()
    }
}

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

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct BillLine {
    pub price: i64,
    pub disc: i64,
    pub total: i64,
}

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

/// سطر مرتجع: السعر يؤخذ من الفاتورة الأصلية. `idx` رقم السطر فيها (الإصدارات الأقدم: بالصنف وحده).
/// ويُستخدم أيضاً (الصنف والكمية) في المناقلات والجرد والتصنيع.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RetLine {
    pub item: String,
    pub qty: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idx: Option<i64>,
}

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

/// سطر قيد يدوي: موجب = مدين، سالب = دائن
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JLine {
    pub account: String,
    pub cur: Cur,
    pub amount: i64,
    #[serde(default)]
    pub party: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PartyKind {
    #[default]
    Customer,
    Vendor,
    Both,
}

impl PartyKind {
    pub fn code(self) -> &'static str {
        match self {
            PartyKind::Customer => "customer",
            PartyKind::Vendor => "vendor",
            PartyKind::Both => "both",
        }
    }
}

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
    pub fn code(self) -> &'static str {
        match self {
            AccKind::Asset => "asset",
            AccKind::Liability => "liability",
            AccKind::Equity => "equity",
            AccKind::Income => "income",
            AccKind::Expense => "expense",
        }
    }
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

/// كل العمليات. الحقول الجديدة لها قيم افتراضية فتبقى بيانات الإصدار 2.0 صالحة.
/// cash = حساب الصندوق (فارغ = صندوق العملة الافتراضي)، wh = المستودع (فارغ = الرئيسي).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Op {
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
    ItemArchive { id: String },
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
    /// جرد: الكمية الفعلية في المستودع
    StockSet {
        item: String,
        qty: i64,
        #[serde(default)]
        wh: Option<String>,
    },
    StockTransfer { item: String, from: String, to: String, qty: i64 },
    /// مناقلة عدة أصناف بين مستودعين
    StockMove { from: String, to: String, lines: Vec<RetLine>, note: String },
    /// جرد مستودع: الكميات الفعلية لعدة أصناف
    Stocktake { wh: String, lines: Vec<RetLine>, note: String },
    /// تغيير الأسعار بنسبة (×100) لفئة أو للكل، ومعها التكلفة إن طُلب
    PriceChange { pct: i64, #[serde(default)] category: Option<String>, cost: bool },
    WarehouseSave { id: String, name: String, #[serde(default, skip_serializing_if = "is_default")] branch: String },
    WarehouseDelete { id: String },
    /// وصفة تصنيع: مكوّنات تنتج كمية من صنف
    RecipeSave { id: String, item: String, qty: i64, parts: Vec<RetLine>, note: String },
    RecipeArchive { id: String },
    /// تصنيع (أو تفكيك): `qty` المنتج النهائي، و`parts` ما استُهلك فعلاً
    Assemble { recipe: String, item: String, qty: i64, parts: Vec<RetLine>, #[serde(default)] wh: Option<String>, reverse: bool, rate: i64, #[serde(default, skip_serializing_if = "is_default")] rates: Rates, note: String },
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
    CustomerArchive { id: String },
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
    /// `credit`: يُخصم من حساب الطرف (صح) أو يُرد نقداً (خطأ). فارغ = كما بيعت الفاتورة
    SaleReturn {
        sale: String,
        lines: Vec<RetLine>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit: Option<bool>,
    },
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
    PurchaseReturn {
        purchase: String,
        lines: Vec<RetLine>,
        #[serde(default)]
        cash: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        credit: Option<bool>,
    },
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
    QuoteCancel { id: String },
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
    /// شيك وارد من زبون (incoming) أو صادر لمورد
    CheckAdd { id: String, incoming: bool, party: String, cur: Cur, amount: i64, no: String, bank: String, due: i64, note: String },
    /// act: collect (تحصيل أو صرف)، endorse (تجيير لمورد)، bounce (مرتجع)
    CheckAct { check: String, act: String, #[serde(default)] cash: Option<String>, #[serde(default)] party: Option<String> },
    /// وردية: `open` المبلغ في الدرج عند الفتح
    ShiftOpen { id: String, open: Sums, note: String },
    ShiftClose { id: String, counted: Sums, note: String },
    /// دين سابق على زبون (رصيد افتتاحي)
    Debt { customer: String, cur: Cur, amount: i64, note: String },
    /// دين سابق لمورد علينا
    VendorDebt { vendor: String, cur: Cur, amount: i64, note: String },
    Expense { account: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
    Income { account: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
    Transfer { from: String, to: String, cur: Cur, amount: i64, note: String },
    /// تصريف عملة: من صندوق بعملة إلى صندوق بعملة أخرى
    Exchange { from: String, from_cur: Cur, from_amount: i64, to: String, to_cur: Cur, to_amount: i64, note: String },
    Journal { memo: String, lines: Vec<JLine> },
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
    AccountDelete { id: String },
    /// حذف صندوق: رصيده يُنقل إلى حساب آخر (`to`: صندوق أو رأس المال)، وحركاته السابقة تبقى
    BoxClose { id: String, #[serde(default)] to: Option<String> },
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
    CurrencyDelete { code: String },
    /// أسعار جديدة للعملات المربوطة بالدولار
    RatesUpdate { rates: Rates },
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
    InstallmentEdit { plan: String, n: i64, due: i64, note: String },
    InstallmentCancel { id: String },
    StaffSave { id: String, name: String, salary: i64, cur: Cur, active: bool, #[serde(default, skip_serializing_if = "is_default")] more: StaffMore },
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
    Advance { staff: String, cur: Cur, amount: i64, note: String, #[serde(default)] cash: Option<String> },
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
    AssetEdit { id: String, name: String, code: String, category: String },
    /// إهلاك شهر (YYYY-MM) لكل الأصول، مرة واحدة لكل شهر
    Depreciate { month: String },
    AssetDispose { id: String, amount: i64, #[serde(default)] cash: Option<String> },
    /// المدير راجع عملية موظف
    Review { target: String },
    /// إلغاء مستند (target = معرّف العملية)
    Void { target: String },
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
    /// عملية من إصدار أحدث: تُحفظ ولا تُطبَّق
    #[serde(other)]
    Unknown,
}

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
    /// وقت التسجيل الفعلي
    pub fn recorded(&self) -> i64 {
        self.rec.unwrap_or(self.at)
    }
    /// صاحب العملية: الموظف الداخل، وإلا الجهاز
    pub fn who(&self) -> &str {
        self.staff.as_deref().unwrap_or(&self.dev)
    }
}

impl Op {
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

    /// ما يلغيه الموظف أو يعدّله إن مُنح الصلاحية. مستندات الشراء والدفع للمدير وحده
    pub fn staff_voidable(&self) -> bool {
        matches!(self, Op::Sale { .. } | Op::SaleReturn { .. } | Op::Payment { .. } | Op::FreeReturn { sale: true, .. })
    }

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

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("مصدر العشوائية غير متاح");
    b
}

/// معرّف عشوائي قصير (16 بايت بترميز base64url).
pub fn new_id() -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<16>())
}
