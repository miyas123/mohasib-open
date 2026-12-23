//! The built-in chart of accounts. Codes are fixed: operations and posting rules refer to them.
//!
//! دليل الحسابات الجاهز (على طريقة Akaunting: أصول، خصوم، حقوق ملكية، إيرادات، مصاريف).
//! الحسابات المعرّفة هنا ثابتة في كل الأجهزة؛ المدير يضيف حسابات أخرى بعملية AccountSave.

use crate::ops::{AccKind, Cur};

/// Cash box in pounds.
pub const CASH_SYP: &str = "1101";
/// Cash box in dollars.
pub const CASH_USD: &str = "1102";
/// Bank account.
pub const BANK: &str = "1103";
/// What customers owe.
pub const RECEIVABLE: &str = "1110";
/// Stock at cost.
pub const INVENTORY: &str = "1120";
/// Advances to staff.
pub const ADVANCES: &str = "1130";
/// Fixed assets at cost.
pub const FIXED_ASSETS: &str = "1201";
/// Accumulated depreciation.
pub const ACCUM_DEPRECIATION: &str = "1202";
/// What the shop owes to vendors.
pub const PAYABLE: &str = "2101";
/// Owner's capital.
pub const CAPITAL: &str = "3101";
/// Opening balances.
pub const OPENING: &str = "3102";
/// Currency exchange: keeps each currency balanced on its own.
pub const EXCHANGE: &str = "3103";
/// Sales.
pub const SALES: &str = "4101";
/// Returns from customers.
pub const SALES_RETURNS: &str = "4102";
/// Other income.
pub const OTHER_INCOME: &str = "4103";
/// Cost of goods sold.
pub const COGS: &str = "5101";
/// Salaries.
pub const SALARIES: &str = "5102";
/// Depreciation expense.
pub const DEPRECIATION: &str = "5106";
/// Stock-count differences.
pub const STOCK_DIFF: &str = "5107";
/// Other expenses.
pub const OTHER_EXPENSE: &str = "5199";
// رموز الإصدار 2.3 تنتهي بـ 9x: لا يولّدها البرنامج لحسابات المستخدم، فلا تتعارض مع ما أضافه سابقاً
/// Cheques received and not collected yet.
pub const CHECKS_IN: &str = "1190";
/// Cheques given and not paid yet.
pub const CHECKS_OUT: &str = "2190";
/// Sales tax owed.
pub const TAX: &str = "2191";
/// Stock value changed by a price change that includes the cost.
pub const REVALUATION: &str = "3190";
/// Discounts given to customers.
pub const DISCOUNTS: &str = "4190";
/// Delivery and extras charged to customers.
pub const SHIPPING: &str = "4191";

/// Built-in accounts: code, name, kind, parent, and whether it is a cash box.
///
/// (الرمز، الاسم، النوع، الأب، صندوق؟)
pub const DEFAULT: &[(&str, &str, AccKind, &str, bool)] = &[
    ("1", "الأصول", AccKind::Asset, "", false),
    ("11", "الأصول المتداولة", AccKind::Asset, "1", false),
    (CASH_SYP, "الصندوق - ليرة", AccKind::Asset, "11", true),
    (CASH_USD, "الصندوق - دولار", AccKind::Asset, "11", true),
    (BANK, "البنك", AccKind::Asset, "11", true),
    (RECEIVABLE, "ذمم الزبائن", AccKind::Asset, "11", false),
    (INVENTORY, "المخزون", AccKind::Asset, "11", false),
    (ADVANCES, "سلف الموظفين", AccKind::Asset, "11", false),
    (CHECKS_IN, "شيكات برسم التحصيل", AccKind::Asset, "11", false),
    ("12", "الأصول الثابتة", AccKind::Asset, "1", false),
    (FIXED_ASSETS, "الأصول الثابتة (التكلفة)", AccKind::Asset, "12", false),
    (ACCUM_DEPRECIATION, "مجمع الإهلاك", AccKind::Asset, "12", false),
    ("2", "الخصوم", AccKind::Liability, "", false),
    (PAYABLE, "ذمم الموردين", AccKind::Liability, "2", false),
    (CHECKS_OUT, "شيكات برسم الدفع", AccKind::Liability, "2", false),
    (TAX, "ضريبة المبيعات المستحقة", AccKind::Liability, "2", false),
    ("3", "حقوق الملكية", AccKind::Equity, "", false),
    (CAPITAL, "رأس المال", AccKind::Equity, "3", false),
    (OPENING, "أرصدة افتتاحية", AccKind::Equity, "3", false),
    (EXCHANGE, "تصريف العملات", AccKind::Equity, "3", false),
    (REVALUATION, "إعادة تقييم المخزون", AccKind::Equity, "3", false),
    ("4", "الإيرادات", AccKind::Income, "", false),
    (SALES, "المبيعات", AccKind::Income, "4", false),
    (SALES_RETURNS, "مردودات المبيعات", AccKind::Income, "4", false),
    (OTHER_INCOME, "إيرادات أخرى", AccKind::Income, "4", false),
    (DISCOUNTS, "خصم ممنوح للزبائن", AccKind::Income, "4", false),
    (SHIPPING, "إيراد النقل والإضافات", AccKind::Income, "4", false),
    ("5", "المصاريف", AccKind::Expense, "", false),
    (COGS, "تكلفة البضاعة المباعة", AccKind::Expense, "5", false),
    (SALARIES, "الرواتب", AccKind::Expense, "5", false),
    ("5103", "الإيجار", AccKind::Expense, "5", false),
    ("5104", "الكهرباء والأمبيرات", AccKind::Expense, "5", false),
    ("5105", "النقل والمواصلات", AccKind::Expense, "5", false),
    (DEPRECIATION, "الإهلاك", AccKind::Expense, "5", false),
    (STOCK_DIFF, "فروقات الجرد", AccKind::Expense, "5", false),
    ("5108", "الاتصالات والإنترنت", AccKind::Expense, "5", false),
    ("5109", "الصيانة", AccKind::Expense, "5", false),
    (OTHER_EXPENSE, "مصاريف أخرى", AccKind::Expense, "5", false),
];

/// Currency of a built-in cash box; empty means any.
///
/// عملة الصندوق الجاهز (فارغ = كل العملات)
pub fn box_cur(id: &str) -> &'static str {
    match id {
        CASH_SYP => "SYP",
        CASH_USD => "USD",
        _ => "",
    }
}

/// Code of the default cash box of a currency. It is created with the first amount in it.
///
/// رمز الصندوق الذي يُنشأ للعملة عند أول مبلغ بها
pub fn home_box(cur: Cur) -> String {
    match cur {
        Cur::SYP => CASH_SYP.into(),
        Cur::USD => CASH_USD.into(),
        c => format!("cash-{}", c.code()),
    }
}

/// Accounts whose lines must name a party: receivables, payables and staff advances.
///
/// حسابات يحتاجها النظام ولا تُستخدم في القيود اليدوية للأطراف إلا بطرف
pub fn needs_party(acc: &str) -> bool {
    acc == RECEIVABLE || acc == PAYABLE || acc == ADVANCES
}
