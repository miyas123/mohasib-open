//! Exact numbers: amounts × 100, quantities × 1000, stored and calculated as integers.
//!
//! الأرقام: المبالغ تُخزَّن بأصغر وحدة (×100) والكميات بالألف (×1000) كأعداد صحيحة، فلا أخطاء تقريب.

/// Turns Arabic and Persian digits and separators into one form.
///
/// يحوّل الأرقام العربية والفارسية والفواصل العربية إلى صيغة واحدة.
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\u{0660}'..='\u{0669}' => out.push((b'0' + (ch as u32 - 0x0660) as u8) as char),
            '\u{06F0}'..='\u{06F9}' => out.push((b'0' + (ch as u32 - 0x06F0) as u8) as char),
            '\u{066B}' => out.push('.'),                                 // ٫ فاصلة عشرية
            '\u{066C}' | ',' | '\u{060C}' | ' ' | '\u{00A0}' | '_' => {} // فواصل الآلاف
            '\u{2212}' => out.push('-'),
            _ => out.push(ch),
        }
    }
    out
}

/// Largest number accepted in an operation, in its stored unit.
///
/// أكبر رقم يُقبل في عملية، بوحدة تخزينه: 10 تريليون ليرة، أو ألف مليار قطعة
pub const MAX: i64 = 1_000_000_000_000_000;
/// Error text for a number above [`MAX`].
pub const TOO_BIG: &str = "الرقم كبير جداً. راجع الكميات والأسعار";

/// Reads a decimal with a fixed number of places: `parse_fixed("12.5", 2)` is 1250.
///
/// يقرأ عدداً عشرياً بعدد منازل ثابت: parse_fixed("12.5", 2) = 1250.
pub fn parse_fixed(input: &str, places: u32) -> Result<i64, String> {
    let s = normalize(input.trim());
    if s.is_empty() {
        return Err("أدخل رقماً".into());
    }
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.as_str()),
    };
    let (int_part, frac_part) = match body.split_once('.') {
        Some((a, b)) => (a, b),
        None => (body, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return Err("أدخل رقماً".into());
    }
    if !int_part.chars().all(|c| c.is_ascii_digit()) || !frac_part.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("«{}» ليس رقماً صحيحاً", input.trim()));
    }
    if frac_part.len() > places as usize {
        return Err(format!("الحد الأقصى {} منازل بعد الفاصلة", places));
    }
    let scale = 10i128.pow(places);
    let int_val: i128 = if int_part.is_empty() { 0 } else { int_part.parse::<i128>().map_err(|_| "الرقم كبير جداً".to_string())? };
    let mut frac = frac_part.to_string();
    while frac.len() < places as usize {
        frac.push('0');
    }
    let frac_val: i128 = if frac.is_empty() { 0 } else { frac.parse().unwrap_or(0) };
    let v = int_val.checked_mul(scale).and_then(|x| x.checked_add(frac_val)).ok_or("الرقم كبير جداً")?;
    if v > MAX as i128 {
        return Err(TOO_BIG.into());
    }
    Ok(if neg { -(v as i64) } else { v as i64 })
}

/// Reads an amount × 100.
///
/// مبلغ بوحدة القرش (منزلتان).
pub fn parse_amount(s: &str) -> Result<i64, String> {
    parse_fixed(s, 2)
}

/// Reads a quantity × 1000.
///
/// كمية بثلاث منازل (كيلو، متر...).
pub fn parse_qty(s: &str) -> Result<i64, String> {
    parse_fixed(s, 3)
}

/// Value of a quantity (× 1000) at a precise unit cost (× 100,000), rounded.
///
/// قيمة كمية (×1000) بتكلفة وحدة مضاعفة الدقة (×100000)، مقرّبة لأقرب وحدة
pub fn value_m(qty_milli: i64, cost_m: i64) -> i64 {
    div_round(qty_milli as i128 * cost_m as i128, 1_000_000)
}

/// Division rounded to the nearest whole number, half away from zero.
///
/// قسمة مقرّبة لأقرب عدد صحيح (النصف بعيداً عن الصفر). ما فوق 10^18 يقف عندها ولا يلتف إلى رقم خاطئ:
/// لا يصل إليها إلا عملية قديمة سُجّلت قبل حدّ MAX، ويبقى مجموع عدة منها ضمن i64.
pub fn div_round(a: i128, b: i128) -> i64 {
    if b == 0 {
        return 0;
    }
    let (a, b) = if b < 0 { (-a, -b) } else { (a, b) };
    (if a >= 0 { (a + b / 2) / b } else { (a - b / 2) / b }).clamp(-1_000_000_000_000_000_000, 1_000_000_000_000_000_000) as i64
}

/// a × b ÷ c, rounded, without overflow in between.
///
/// a × b ÷ c مقرّبة
pub fn mul_div(a: i64, b: i64, c: i64) -> i64 {
    div_round(a as i128 * b as i128, c as i128)
}

/// Text for searching: letter forms, marks and digits are made equal.
///
/// نص البحث: بلا تشكيل ولا تطويل، وأشكال الألف والياء والتاء والهمزة واحدة، والأرقام لاتينية
pub fn fold(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}' | '\u{0640}'))
        .flat_map(|c| {
            let c = match c {
                'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
                'ى' | 'ئ' | 'ی' => 'ي',
                'ة' => 'ه',
                'ؤ' => 'و',
                'ک' => 'ك',
                '\u{0660}'..='\u{0669}' => (b'0' + (c as u32 - 0x0660) as u8) as char,
                '\u{06F0}'..='\u{06F9}' => (b'0' + (c as u32 - 0x06F0) as u8) as char,
                c => c,
            };
            c.to_lowercase()
        })
        .collect()
}

/// Quantity (× 1000) × price (× 100), rounded.
///
/// قيمة سطر: الكمية (×1000) × السعر (×100) ÷ 1000، مقرّبة لأقرب وحدة.
pub fn line_total(qty_milli: i64, price: i64) -> i64 {
    div_round(qty_milli as i128 * price as i128, 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arabic_and_latin_digits() {
        assert_eq!(parse_amount("1234.5"), Ok(123450));
        assert_eq!(parse_amount("١٬٢٣٤٫٥٦"), Ok(123456));
        assert_eq!(parse_amount("۱۲"), Ok(1200));
        assert_eq!(parse_amount(" 1,000 "), Ok(100000));
        assert_eq!(parse_amount(".5"), Ok(50));
        assert_eq!(parse_qty("-2.25"), Ok(-2250));
        assert_eq!(parse_qty("3"), Ok(3000));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_amount("").is_err());
        assert!(parse_amount("abc").is_err());
        assert!(parse_amount("1.234").is_err());
        assert!(parse_amount("1.2.3").is_err());
        assert!(parse_amount("-").is_err());
        assert!(parse_amount("99999999999999999999").is_err());
    }

    #[test]
    fn search_text_and_conversion() {
        use crate::ops::{Cur, Rates};
        let r = Rates::syp(1_515_000).with(Cur::parse("TRY").unwrap(), 43_150_000);
        assert_eq!(fold("شَايٌ أخضر إكسترا ٢٥٠"), "شاي اخضر اكسترا 250");
        assert_eq!(fold("مكتبـــة Tea"), fold("مكتبه TEA"));
        assert_eq!(r.conv(1000, Cur::USD, Cur::SYP), Some(15_150_000)); // 10$ × 15150
        assert_eq!(r.conv(15_150_000, Cur::SYP, Cur::USD), Some(1000));
        assert_eq!(r.conv(1000, Cur::USD, Cur::parse("TRY").unwrap()), Some(43_150)); // 10$ = 431.5 ليرة تركية
        assert_eq!(Rates::default().conv(500, Cur::SYP, Cur::USD), None);
        assert_eq!(value_m(24_000, 4167), 100); // 24 قطعة بتكلفة 0.041667$ = دولار
    }

    #[test]
    fn line_totals_round() {
        assert_eq!(line_total(1000, 2500), 2500);
        assert_eq!(line_total(1500, 333), 500); // 499.5 → 500
        assert_eq!(line_total(250, 1000), 250);
        assert_eq!(line_total(-1000, 2500), -2500);
    }
}
