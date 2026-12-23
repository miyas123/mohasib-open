//! دليل الحسابات الجاهز (على طريقة Akaunting: أصول، خصوم، حقوق ملكية، إيرادات، مصاريف).
//! الحسابات المعرّفة هنا ثابتة في كل الأجهزة؛ المدير يضيف حسابات أخرى بعملية AccountSave.

use crate::ops::{AccKind, Cur};

pub const CASH_SYP: &str = "1101";
pub const CASH_USD: &str = "1102";
pub const BANK: &str = "1103";
pub const RECEIVABLE: &str = "1110";
pub const INVENTORY: &str = "1120";
pub const ADVANCES: &str = "1130";
pub const FIXED_ASSETS: &str = "1201";
pub const ACCUM_DEPRECIATION: &str = "1202";
pub const PAYABLE: &str = "2101";
pub const CAPITAL: &str = "3101";
pub const OPENING: &str = "3102";
pub const EXCHANGE: &str = "3103";
pub const SALES: &str = "4101";
pub const SALES_RETURNS: &str = "4102";
pub const OTHER_INCOME: &str = "4103";
pub const COGS: &str = "5101";
pub const SALARIES: &str = "5102";
pub const DEPRECIATION: &str = "5106";
pub const STOCK_DIFF: &str = "5107";
pub const OTHER_EXPENSE: &str = "5199";
// رموز الإصدار 2.3 تنتهي بـ 9x: لا يولّدها البرنامج لحسابات المستخدم، فلا تتعارض مع ما أضافه سابقاً
pub const CHECKS_IN: &str = "1190";
pub const CHECKS_OUT: &str = "2190";
pub const TAX: &str = "2191";
pub const REVALUATION: &str = "3190";
pub const DISCOUNTS: &str = "4190";
pub const SHIPPING: &str = "4191";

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

/// عملة الصندوق الجاهز (فارغ = كل العملات)
pub fn box_cur(id: &str) -> &'static str {
    match id {
        CASH_SYP => "SYP",
        CASH_USD => "USD",
        _ => "",
    }
}

/// رمز الصندوق الذي يُنشأ للعملة عند أول مبلغ بها
pub fn home_box(cur: Cur) -> String {
    match cur {
        Cur::SYP => CASH_SYP.into(),
        Cur::USD => CASH_USD.into(),
        c => format!("cash-{}", c.code()),
    }
}

/// حسابات يحتاجها النظام ولا تُستخدم في القيود اليدوية للأطراف إلا بطرف
pub fn needs_party(acc: &str) -> bool {
    acc == RECEIVABLE || acc == PAYABLE || acc == ADVANCES
}
