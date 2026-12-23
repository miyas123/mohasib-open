// المستندات المطبوعة: فاتورة وعرض وسند وكشف وتقرير وردية وملصقات (A4 و80 مم)، وطباعتها ومشاركتها.
// الورقة نفسها تظهر في المعاينة، وتُطبع، وتُحوَّل إلى صورة وPDF. تنسيقها هنا وحده (PAPER_CSS): الصورة لا ترى style.css. المبالغ فيها بعملتها الأصلية دائماً.
'use strict';

const PAPER_CSS = `.paper{background:#fff;color:#14211c;font-family:Alexandria,"Segoe UI",Tahoma,"Noto Sans Arabic",sans-serif;direction:rtl;text-align:right;line-height:1.6;-webkit-print-color-adjust:exact;print-color-adjust:exact}
.paper,.paper *,.lbls,.lbls *{box-sizing:border-box}.paper table{width:100%;border-collapse:collapse}.paper h1,.paper h3,.paper p{margin:0}.paper h1{font-weight:700;line-height:1.4}
.paper .c{text-align:center}.paper .e{text-align:left}.paper .b,.paper b{font-weight:600}.paper .s{color:#576a61;font-size:11.5px}.paper .m,.paper .num{unicode-bidi:isolate;white-space:nowrap;font-variant-numeric:tabular-nums}.paper .num{direction:ltr}.paper .red{color:#b3332a}.paper .green{color:#1a7a44}.paper .tag{font-size:12px}
.paper .logo-img{max-height:62px;max-width:150px;display:block}
.paper.a4{width:186mm;max-width:none;padding:6mm;font-size:12.5px}
.paper.a4 .head td{vertical-align:top;padding:0}.paper.a4 .head h1{font-size:23px;color:#0b4437}.paper.a4 .head .logo-img{margin-bottom:6px}
.paper .kind{font-size:19px;font-weight:600;color:#0b4437;line-height:1.5}.paper .no{display:inline-block;background:#0b4437;color:#fff;border-radius:7px;padding:1px 13px;font-size:15px;font-weight:600;margin:2px 0 4px}
.paper .rule{height:4px;background:#0b4437;border-radius:2px;margin:12px 0;border-left:74px solid #c9851a}
.paper .who{margin:0 0 14px;table-layout:fixed}.paper .who td{padding:0 0 0 10px;vertical-align:top;font-weight:600;font-size:13.5px}.paper .who small{display:block;font-size:11px;font-weight:400;color:#576a61}
.paper .items th{text-align:center}.paper.a4 .items th{background:#e3f0ea;color:#0b4437;font-weight:600;padding:7px 8px;font-size:11.5px}.paper.a4 .items th:first-child{border-radius:0 8px 8px 0}.paper.a4 .items th:last-child{border-radius:8px 0 0 8px}
.paper.a4 .items td{border-bottom:1px solid #e1e8e4;padding:7px 8px;vertical-align:top}.paper.a4 .items tr{page-break-inside:avoid}.paper.a4 .items .foot td{font-weight:600;background:#f3f8f5;border-bottom:2px solid #0b4437}
.paper .box{border:1px solid #cfdad4;border-radius:9px;padding:9px 13px;margin:12px 0}
.paper .tot{display:table;font-size:inherit}.paper .tot td{padding:4px 12px}.paper.a4 .tot{width:58%;margin:12px auto 0 0}.paper .tot tr{page-break-inside:avoid}
.paper.a4 .grand td{background:#0b4437;color:#fff;font-size:17px;font-weight:600;padding:9px 12px}.paper.a4 .grand td:first-child{border-radius:0 9px 9px 0}.paper.a4 .grand td:last-child{border-radius:9px 0 0 9px}.paper.a4 .due td{font-size:14px;font-weight:600;color:#b3332a;border-bottom:1px solid #e1e8e4}
.paper .bye{text-align:center;margin-top:20px;font-size:13px;color:#0b4437;font-weight:500}
.paper .amount{background:#e3f0ea;color:#0b4437;border-radius:11px;padding:12px 16px;margin:0 0 12px;font-size:24px;font-weight:700;text-align:center}.paper .letter{font-size:14px;line-height:2.1}
.paper.p80{width:72mm;padding:1mm;font-size:12px;color:#000;line-height:1.5}.paper.p80 .s,.paper.p80 .who small{color:#000;font-size:11px}.paper.p80 h1{font-size:18px;text-align:center}.paper.p80 .logo-img{margin:0 auto 4px;max-height:46px}.paper.p80 hr{border:0;border-top:1px dashed #000;margin:6px 0}
.paper.p80 td,.paper.p80 th{padding:2px 0;vertical-align:top}.paper.p80 .items th{border-bottom:1px solid #000;font-size:11px}.paper.p80 .grand td{font-size:16px;font-weight:700;border-top:2px solid #000;border-bottom:2px solid #000;padding:5px 0}.paper.p80 .due td{font-weight:700}.paper.p80 .bye{color:#000;margin-top:10px}
.paper.p80 .amount{background:none;color:#000;border:2px solid #000;font-size:18px;padding:6px;margin:6px 0}.paper.p80 .box{border-color:#000;padding:6px;margin:6px 0}
.paper .sign{margin-top:38px;table-layout:fixed}.paper .sign td{text-align:center;padding-top:6px}.paper .sign i{display:block;border-top:1px solid #8a9a92;margin:40px 14% 0}
.lbls{background:#fff;color:#000;direction:rtl;font-family:Alexandria,"Segoe UI",Tahoma,"Noto Sans Arabic",sans-serif}.lbl{display:flex;flex-direction:column;justify-content:space-between;text-align:center;overflow:hidden;line-height:1.2}.lbl .nm{font-weight:700;overflow:hidden}.lbl .cd{direction:ltr}.lbl .pr{font-weight:700}
.lbls.g24{display:grid;grid-template-columns:repeat(3,1fr);grid-gap:3mm;gap:3mm;width:194mm}.g24 .lbl{border:1px dashed #bbb;border-radius:4px;padding:2.5mm;height:33mm;page-break-inside:avoid}.g24 .st,.g24 .cd{font-size:9px}.g24 .nm,.g24 .pr{font-size:11px}.g24 .nm{max-height:2.4em}
.one .lbl{page-break-after:always;break-after:page}.one .st,.one .cd{font-size:7.5px}.one .nm{font-size:9px;white-space:nowrap;text-overflow:ellipsis}.one .pr{font-size:9.5px}.l5025 .lbl{width:48mm;height:23mm}.l4030 .lbl{width:38mm;height:28mm}`;
{ const s = document.createElement('style'); s.textContent = PAPER_CSS; document.head.appendChild(s); }

const PAGE = { A4: 'size:A4;margin:10mm', '80mm': 'size:80mm auto;margin:3mm', '50x25': 'size:50mm 25mm;margin:1mm', '40x30': 'size:40mm 30mm;margin:1mm', 'A4-24': 'size:A4;margin:8mm' };

// ---------- الباركود (Code128B) ----------
const C128 = '212222222122222221121223121322131222122213122312132212221213221312231212112232122132122231113222123122123221223211221132221231213212223112312131311222321122321221312212322112322211212123212321232121111323131123131321112313132113132311211313231113231311112133112331132131113123113321133121313121211331231131213113213311213131311123311321331121312113312311332111314111221411431111111224111422121124121421141122141221112214112412122114122411142112142211241211221114413111241112134111111242121142121241114212124112124211411212421112421211212141214121412121111143111341131141114113114311411113411311113141114131311141411131211412211214211232'.match(/.{6}/g);
function code128(text, h = 40, bar = 1.4) {
  const clean = String(text || '0').replace(/[^\x20-\x7e]/g, '') || '0';
  let check = 104;
  const codes = [104].concat(clean.split('').map((ch, i) => { const c = ch.charCodeAt(0) - 32; check += c * (i + 1); return c; }));
  codes.push(check % 103);
  let x = 10, rects = '';
  codes.map((c) => C128[c]).concat('2331112').forEach((p) => p.split('').forEach((w, i) => {
    if (i % 2 === 0) rects += `<rect x="${(x * bar).toFixed(2)}" y="0" width="${(w * bar).toFixed(2)}" height="${h}"/>`;
    x += +w;
  }));
  const W = ((x + 10) * bar).toFixed(1);
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${h}" preserveAspectRatio="none" style="width:100%;max-width:${W}px;height:${h}px;display:block;margin:0 auto">${rects}</svg>`;
}

// ---------- رأس المستند ----------
const goodLogo = (l) => /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(l || '');
const logoTag = (s) => (goodLogo(s.logo) ? `<img class="logo-img" src="${s.logo}" alt="">` : '');
const line = (label, v) => (v ? `<div>${label}: ${v}</div>` : '');
function paper(kind, shop, title, meta, body) {
  shop = shop || {};
  const contact = dots(esc(shop.address), esc(shop.phone)), tax = shop.tax_no ? `<div class="s">الرقم الضريبي: ${esc(shop.tax_no)}</div>` : '';
  const foot = shop.footer ? `<p class="bye">${esc(shop.footer)}</p>` : '';
  if (kind === '80mm') return `<div class="paper p80">${logoTag(shop)}<h1>${esc(shop.name)}</h1><div class="c s">${contact}</div>${tax ? `<div class="c">${tax}</div>` : ''}<hr/><div class="c b">${esc(title)}</div>${meta}<hr/>${body}${foot}</div>`;
  return `<div class="paper a4"><table class="head"><tr><td>${logoTag(shop)}<h1>${esc(shop.name)}</h1><div class="s">${contact}</div>${tax}</td><td class="e"><div class="kind">${esc(title)}</div>${meta}</td></tr></table><div class="rule"></div>${body}${foot}</div>`;
}
const noTag = (no, kind) => (no ? (kind === '80mm' ? line('رقم', `<b class="num">${esc(no)}</b>`) : `<div class="no num">${esc(no)}</div>`) : '');
/** خانات تعريف المستند: عنوان صغير فوق قيمته */
const whoHtml = (list, kind) => (kind === '80mm' ? list.map((w) => line(w[0], w[1])).join('') : list.length ? `<table class="who"><tr>${list.map((w) => `<td><small>${w[0]}</small>${w[1]}</td>`).join('')}</tr></table>` : '');

// ---------- الفاتورة والعرض ----------
const docTitle = (d) => d.doc === 'quote' ? (d.is_order ? 'طلبية شراء' : 'عرض سعر') : d.doc === 'return' ? (d.side === 'sale' ? 'مرتجع بيع' : 'مرتجع شراء') : d.doc === 'purchase' ? 'فاتورة شراء' : 'فاتورة بيع';
const docParty = (d) => d.customer_name || d.vendor_name || d.name || '';
const docCredit = (d) => !!(d.debt || d.credit);
const lineQty = (l) => (l.packs ? `${qtyStr(l.packs)} ${l.unit}` : qtyStr(l.qty));
/** سعر السطر وخصمه وإجماليه بعملة الفاتورة، وإلا بعملة المادة */
const lineBill = (l, t) => { const b = l.bill || l, cur = l.bill && t.bill ? t.bill.cur : l.cur; return { cur, price: b.price, disc: b.disc || 0, total: b.total !== undefined ? b.total : Math.round((l.packs || l.qty) * b.price / 1000) - (b.disc || 0) }; };

/** أرقام المستند كما حُفظت: مبلغ لكل عملة، أو كلها بعملة الفاتورة إن كانت لها عملة */
function docSums(d) {
  const t = d.terms || {}, b = t.bill, trade = d.doc === 'sale' || d.doc === 'purchase', of = (k) => (b ? one(b.cur, b[k]) : t[k] || {});
  const sub = b ? one(b.cur, b.sub) : total(d.lines, (l) => one(l.cur, lineBill(l, t).total)), all = b ? one(b.cur, b.total) : d.total;
  const paid = !trade ? {} : b && d.bill_paid != null ? one(b.cur, d.bill_paid) : d.paid || {};
  return { sub, disc: of('disc'), tax: d.doc === 'return' && !b ? d.taxes || {} : of('tax'), ship: of('ship'), pct: t.tax_pct || 0, total: all, paid, left: docCredit(d) ? add(all, neg(paid)) : {} };
}

function docHtml(d, kind) {
  const s = docSums(d), t = d.terms || {}, credit = docCredit(d), quote = d.doc === 'quote', pays = (t.pay || []).filter((p) => p.cur !== (t.bill || { cur: p.for_cur }).cur);
  const paidIn = total(pays.filter((p) => !p.credit), (p) => one(p.cur, p.amount)), owed = total(pays.filter((p) => p.credit), (p) => one(p.cur, p.amount));
  const rows = [
    ['المجموع', rawSums(s.sub), !none(s.disc) || !none(s.tax) || !none(s.ship)],
    ['الخصم', '− ' + rawSums(s.disc), !none(s.disc)],
    [`الضريبة${s.pct ? ` (${plain(s.pct)}%)` : ''}`, rawSums(s.tax), !none(s.tax)],
    ['نقل وإضافات', rawSums(s.ship), !none(s.ship)],
    ['الإجمالي', rawSums(s.total), true, 'grand'],
    ['المدفوع', rawSums(s.paid), credit && !none(s.paid)],
    [d.doc === 'purchase' ? 'دُفع بعملة أخرى' : 'قُبض بعملة أخرى', rawSums(paidIn), !none(paidIn)],
    [d.doc === 'return' ? 'على الحساب' : 'الباقي على الحساب', rawSums(s.left), credit && !none(s.left), 'due'],
    ['سُجّل على الحساب', rawSums(owed), credit && !none(owed)],
    ...(d.plans || []).map((p) => ['تقسيط', `${raw(p.total, p.cur)} على ${p.count} أقساط`, true]),
    ['رصيد الحساب الآن', balText(d.balance), d.balance && credit],
  ].filter((r) => r[2]);
  const tot = `<table class="tot">${rows.map((r) => `<tr class="${r[3] || ''}"><td>${r[0]}</td><td class="e">${r[1]}</td></tr>`).join('')}</table>`;
  const meta = noTag(d.no, kind) + (kind === '80mm' ? line('التاريخ', when(d.at)) : `<div>${when(d.at)}</div>`) + (d.ref_no ? line('مرتجع من فاتورة', esc(d.ref_no)) : '') + (quote && d.valid ? line('صالح حتى', dayStr(d.valid)) : '') + (d.voided || d.cancelled ? '<div class="b red">ملغاة</div>' : '');
  const mixed = d.lines.some((l) => l.cur !== (t.bill || {}).cur) || !none(paidIn), rate = t.bill ? (mixed && t.bill.cur !== 'USD' ? [t.bill.per / 1e6, t.bill.cur] : 0) : t.rate && s.total.USD ? [t.rate / 100, 'SYP'] : 0;
  const who = [docParty(d) ? [quote && !d.is_order ? 'إلى' : 'الاسم', esc(docParty(d))] : null, quote || d.doc === 'return' ? null : ['الدفع', credit ? 'على الحساب' : 'نقدي'], ['الموظف', esc(d.by)], rate ? ['سعر الصرف', `<span class="m">$1 = ${fmtNum(rate[0], rate[0] < 10 ? 4 : 2)} ${esc(symOf(rate[1]))}</span>`] : null].filter(Boolean);
  const note = t.note || d.note;
  if (kind === '80mm') {
    const items = d.lines.map((l) => { const b = lineBill(l, t); return `<tr><td colspan="2">${esc(l.name)}${l.note ? ` <span class="s">(${esc(l.note)})</span>` : ''}</td></tr><tr><td>${lineQty(l)} × ${raw(b.price, b.cur)}${b.disc ? ` <span class="s">خصم ${raw(b.disc, b.cur)}</span>` : ''}</td><td class="e b">${raw(b.total, b.cur)}</td></tr>`; }).join('');
    return paper(kind, d.shop, docTitle(d), meta + whoHtml(who, kind), `<table>${items}</table><hr/>${tot}${note ? `<hr/><div>${esc(note)}</div>` : ''}<div style="margin-top:8px">${code128(`${docCode(d)}${d.no}`, 30, 1.2)}</div>`);
  }
  const items = d.lines.map((l, i) => { const b = lineBill(l, t); return `<tr><td class="c s">${i + 1}</td><td>${esc(l.name)}${b.disc || l.note ? `<div class="s">${[b.disc ? `خصم ${raw(b.disc, b.cur)}` : '', esc(l.note)].filter(Boolean).join('، ')}</div>` : ''}</td><td class="c">${lineQty(l)}</td><td class="c">${raw(b.price, b.cur)}</td><td class="e b">${raw(b.total, b.cur)}</td></tr>`; }).join('');
  return paper(kind, d.shop, docTitle(d), meta, `${whoHtml(who, kind)}
    <table class="items"><thead><tr><th style="width:36px">#</th><th style="text-align:right">المادة</th><th>الكمية</th><th>السعر</th><th style="text-align:left">الإجمالي</th></tr></thead><tbody>${items}</tbody></table>${tot}${note ? `<div class="box">${esc(note)}</div>` : ''}`);
}
const docCode = (d) => ({ sale: 'S', purchase: 'P', return: 'R', quote: 'Q' }[d.doc] || '');
/** رصيد الطرف: الموجب عليه، والسالب له */
const dirText = (m, pay) => { const on = pos(m), of = add(pos(neg(m)), pay || {}); return [none(on) ? '' : 'عليه ' + rawSums(on), none(of) ? '' : 'له ' + rawSums(of)].filter(Boolean).join('، ') || 'مسوّى'; };
const balText = (b) => (b ? dirText(b.total, b.pay) : '');

function docText(d) {
  const s = docSums(d), t = d.terms || {};
  return textOf([esc((d.shop || {}).name), `${docTitle(d)} رقم ${d.no}`, when(d.at), docParty(d) ? esc(docParty(d)) : '', '', ...d.lines.map((l) => { const b = lineBill(l, t); return `• ${esc(l.name)} (${lineQty(l)}) = ${raw(b.total, b.cur)}`; }), '', none(s.disc) ? '' : `الخصم: ${rawSums(s.disc)}`, `الإجمالي: ${rawSums(s.total)}`, docCredit(d) && !none(s.paid) ? `المدفوع: ${rawSums(s.paid)}` : '', docCredit(d) && !none(s.left) ? `الباقي: ${rawSums(s.left)}` : '', d.valid ? `صالح حتى ${dayStr(d.valid)}` : '', esc((d.shop || {}).footer)].filter((x) => x !== '' && x !== undefined && x !== null).join('\n'));
}

// ---------- السند والكشف والوردية ----------
const VTITLE = { payment: 'سند قبض', vendor_payment: 'سند دفع', expense: 'سند صرف', income: 'سند إيراد', transfer: 'سند تحويل', exchange: 'سند تصريف عملة', journal: 'سند قيد', salary: 'سند صرف راتب', advance: 'سند سلفة', debt: 'دين سابق', vendor_debt: 'دين سابق للمورد', check: 'شيك' };
/** رصيد أُضيف إلى الصندوق أو سُحب منه يُحفظ إيراداً أو مصروفاً على رأس المال */
const vTitle = (v) => (v.op && /^310/.test(v.op.account || '') && /^(income|expense)$/.test(v.kind) ? (v.kind === 'income' ? 'سند إضافة رصيد' : 'سند سحب') : VTITLE[v.kind] || JK[v.kind] || 'سند');
const signHtml = (kind) => `<table class="sign"><tr>${['المستلم', 'المحاسب'].concat(kind === '80mm' ? [] : 'الإدارة').map((x) => `<td>${x}<i></i></td>`).join('')}</tr></table>`;
function voucherHtml(v, kind) {
  const amount = /^(journal|exchange|transfer)$/.test(v.kind) || none(v.total) ? '' : rawSums(mapSums(v.total, Math.abs));
  const jl = !amount ? `<table class="items"><thead><tr><th style="text-align:right">الحساب</th><th>مدين</th><th>دائن</th></tr></thead><tbody>${v.lines.map((l) => `<tr><td>${esc(l.name)}${l.party_name ? `، ${esc(l.party_name)}` : ''}</td><td class="c">${l.amount > 0 ? raw(l.amount, l.cur) : ''}</td><td class="c">${l.amount < 0 ? raw(-l.amount, l.cur) : ''}</td></tr>`).join('')}</tbody></table>` : '';
  const meta = noTag(v.no, kind) + (kind === '80mm' ? line('التاريخ', when(v.at)) : `<div>${when(v.at)}</div>`) + (v.voided ? '<div class="b red">ملغى</div>' : '');
  const who = [v.party_name ? ['الطرف', esc(v.party_name)] : null, amount && !v.party_name ? ['البند', esc(v.account)] : null, amount && v.box ? ['الصندوق', esc(v.box)] : null, ['المستخدم', esc(v.by)]].filter(Boolean);
  return paper(kind, v.shop, vTitle(v), meta, `${amount ? `<div class="amount">${amount}</div>` : ''}${whoHtml(who, kind)}${v.memo ? `<div class="box">${esc(v.memo)}</div>` : ''}${v.balance ? line('رصيد الحساب الآن', `<b>${balText(v.balance)}</b>`) : ''}${jl}${signHtml(kind)}`);
}

/** إشعار رصيد: ورقة قصيرة تُرسل إلى الزبون أو المورد */
function noticeHtml(c, kind) {
  const debit = !none(pos(c.total)), sums = debit ? pos(c.total) : add(pos(neg(c.total)), c.pay);
  return paper(kind, c.shop, 'إشعار رصيد', kind === '80mm' ? line('التاريخ', dayStr(Date.now())) : `<div>${dayStr(Date.now())}</div>`, `<div class="letter">السادة <b>${esc(c.name)}</b> المحترمين،<br/>نحيطكم علماً أن ${none(sums) ? 'حسابكم لدينا مسوّى حتى تاريخه، ولا رصيد عليكم ولا لكم.' : `رصيد حسابكم لدينا حتى تاريخه، ${debit ? 'المستحق لنا عليكم' : 'المستحق لكم علينا'}، هو:`}</div>
    ${none(sums) ? '' : `<div class="amount" style="margin-top:10px">${rawSums(sums)}</div>`}${debit && !none(add(pos(neg(c.total)), c.pay)) ? `<div class="letter">ولكم علينا: <b>${rawSums(add(pos(neg(c.total)), c.pay))}</b></div>` : ''}<div class="letter">نرجو إبلاغنا إن كان لديكم أي اختلاف في هذا الرصيد.</div>${signHtml(kind)}`);
}

/** حركات الكشف من الأقدم، مع رصيد جارٍ: الموجب على الطرف، والسالب له */
function statementRows(c) {
  let sum = c.open;
  return c.entries.filter((e) => !e.voided).slice().reverse().map((e) => { const v = e.side === 'r' ? e.amount : -e.amount; sum = add(sum, one(e.cur, v)); return { e, v, sum }; });
}
const entryText = (e) => dots((JK[e.kind] || e.kind) + (e.no ? ` ${e.no}` : ''), esc(e.note));
function statementHtml(c, kind, from, to) {
  const rows = statementRows(c), last = rows.length ? rows[rows.length - 1].sum : c.open, open = !none(c.open);
  const meta = (from || to ? line('الفترة', `${from ? dayStr(from) : 'البداية'} إلى ${to ? dayStr(to) : 'اليوم'}`) : '') + line('التاريخ', dayStr(Date.now()));
  const end = `<table class="tot"><tr class="grand"><td>الرصيد</td><td class="e">${dirText(last)}</td></tr></table>`;
  if (kind === '80mm') return paper(kind, c.shop, 'كشف حساب: ' + c.name, meta, `<table>${open ? `<tr><td>رصيد سابق</td><td class="e">${dirText(c.open)}</td></tr>` : ''}${rows.map((r) => `<tr><td colspan="2">${dayStr(r.e.at)}، ${entryText(r.e)}</td></tr><tr><td>${r.v > 0 ? 'عليه' : 'له'} ${raw(Math.abs(r.v), r.e.cur)}</td><td class="e">${dirText(r.sum)}</td></tr>`).join('')}</table>${end}`);
  return paper(kind, c.shop, 'كشف حساب', meta, `${whoHtml([['الاسم', esc(c.name)], c.phone ? ['الهاتف', `<span class="num">${esc(c.phone)}</span>`] : null].filter(Boolean), kind)}<table class="items"><thead><tr><th>التاريخ</th><th style="text-align:right">البيان</th><th>عليه</th><th>له</th><th>الرصيد</th></tr></thead><tbody>${open ? `<tr><td></td><td>رصيد سابق</td><td></td><td></td><td class="c">${dirText(c.open)}</td></tr>` : ''}${rows.map((r) => `<tr><td class="c">${dayStr(r.e.at)}</td><td>${entryText(r.e)}</td><td class="c">${r.v > 0 ? raw(r.v, r.e.cur) : ''}</td><td class="c">${r.v < 0 ? raw(-r.v, r.e.cur) : ''}</td><td class="c">${dirText(r.sum)}</td></tr>`).join('')}</tbody></table>${end}`);
}

function shiftHtml(x, kind) {
  const r = (a, b, bold) => `<tr class="${bold ? 'b' : ''}"><td>${a}</td><td class="e">${b}</td></tr>`;
  const diff = x.closed ? r('الفرق', none(x.diff) ? 'مطابق' : rawSums(x.diff), true) : '';
  return paper(kind, x.shop || { name: S.st.shop_name }, `تقرير وردية ${x.no}`, line('الموظف', esc(x.by)) + line('الفتح', when(x.opened)) + line('الإغلاق', x.closed ? when(x.closed) : 'مفتوحة'),
    `<table class="tot" style="width:100%">${r('رصيد البداية', rawSums(x.open))}${r(`المبيعات (${x.sales.count})`, rawSums(x.sales.total))}${x.moves.map((m) => r('نقد: ' + (JK[m.kind] || m.kind), rawSums(m.total))).join('')}${r('المتوقع في الدرج', rawSums(x.exp), true)}${x.closed ? r('المعدود', rawSums(x.counted)) : ''}${diff}</table>${x.note || x.close_note ? `<div>${dots(esc(x.note), esc(x.close_note))}</div>` : ''}`);
}

// ---------- الملصقات ----------
/** list: [{item, copies, pack}]، fmt: 50x25 | 40x30 | A4-24 */
function labelsHtml(list, fmt) {
  const label = (x) => {
    const i = x.item, pack = x.pack && i.pack_factor > 0, code = (pack && i.pack_barcode) || i.barcode || i.code || '0';
    const price = pack ? i.pack_price || Math.round(i.price * i.pack_factor / 1000) : i.price;
    return `<div class="lbl"><div class="st">${esc(S.st.shop_name)}</div><div class="nm">${esc(i.name)}${pack ? ` (${esc(i.pack_unit)})` : ''}</div><div>${code128(code, fmt === '50x25' ? 24 : 30, 1.35)}<div class="cd">${esc(code)}</div></div><div class="pr">${raw(price, i.cur)}</div></div>`;
  };
  const cards = list.map((x) => label(x).repeat(Math.max(1, Math.min(500, Math.round(num(x.copies) || 1))))).join('');
  return `<div class="lbls ${fmt === 'A4-24' ? 'g24' : 'one ' + (fmt === '50x25' ? 'l5025' : 'l4030')}">${cards}</div>`;
}

// ---------- الطباعة والمشاركة ----------
/** طول إيصال 80 مم بالمليمتر: لفة الطابعة تُقطع بعده */
function paperMm(html) {
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;top:0;visibility:hidden';
  box.innerHTML = html;
  document.body.appendChild(box);
  const h = box.offsetHeight;
  box.remove();
  return Math.ceil(h * 25.4 / 96) + 8;
}
/** kind: A4 | 80mm | 50x25 | 40x30 | A4-24 */
async function printPaper(html, kind, title) {
  let st = $('#page-size');
  if (!st) { st = document.createElement('style'); st.id = 'page-size'; document.head.appendChild(st); }
  st.textContent = `@page{${PAGE[kind]}}`;
  $('#print').innerHTML = html;
  await Promise.all(Array.from(document.querySelectorAll('#print img')).map((i) => i.decode ? i.decode().catch(() => 0) : 0));
  if (NATIVE) return NATIVE.print(title, kind === 'A4' || kind === 'A4-24' ? 210 : kind === '80mm' ? 80 : +kind.split('x')[0], kind === 'A4' || kind === 'A4-24' ? 297 : kind === '80mm' ? paperMm(html) : +kind.split('x')[1]);
  if (T && kind === '80mm' && store.get('silent80', false)) {
    try { await T.core.invoke('print_silent', { height: paperMm(html) }); return toast('أُرسلت إلى الطابعة ✓'); } catch (e) { toast(e, true); }
  }
  const old = document.title;
  document.title = title; // اسم ملف PDF
  window.print();
  document.title = old;
}

/** خط الورقة داخل الصورة نفسها: الصورة لا تصل إلى ملفات البرنامج */
let FONT = null;
const fontCss = () => FONT || (FONT = Promise.all(['arabic', 'latin'].map(async (k) => {
  const b = await (await fetch(`fonts/alexandria-${k}.woff2`)).blob();
  const url = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = no; r.readAsDataURL(b); });
  return `@font-face{font-family:Alexandria;font-weight:100 900;src:url(${url.replace(/^data:[^;,]*/, 'data:font/woff2')}) format("woff2");unicode-range:${k === 'arabic' ? 'U+0600-06FF,U+0750-077F,U+200C-200E,U+2010-2011,U+FB50-FDFF,U+FE70-FEFC' : 'U+0000-00FF,U+2012-206F,U+20AC,U+2212'}}`;
})).then((l) => l.join('')).catch(() => { FONT = null; return ''; }));
/** يرسم الورقة في صورة (بلا مكتبات). cuts: أماكن بين الأسطر تصلح لقطع الصفحة */
async function drawPaper(html) {
  const fonts = await fontCss();
  const box = document.createElement('div');
  box.style.cssText = 'position:fixed;top:0;right:0;z-index:-1;background:#fff';
  box.innerHTML = html;
  document.body.appendChild(box);
  const el = box.firstElementChild, r = el.getBoundingClientRect(), w = Math.ceil(r.width), h = Math.ceil(r.height);
  const cuts = Array.from(el.querySelectorAll('tr')).map((t) => Math.ceil(t.getBoundingClientRect().bottom - r.top));
  el.setAttribute('xmlns', 'http://www.w3.org/1999/xhtml');
  const xml = new XMLSerializer().serializeToString(el);
  box.remove();
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject width="100%" height="100%"><div xmlns="http://www.w3.org/1999/xhtml" dir="rtl"><style>${fonts}${PAPER_CSS.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</style>${xml}</div></foreignObject></svg>`;
  const img = new Image();
  await new Promise((ok, bad) => { img.onload = ok; img.onerror = () => bad(new Error('تعذر تجهيز الصورة')); img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg); });
  if (img.decode) await img.decode().catch(() => 0);
  /** جزء من الورقة (من y بارتفاع ph) */
  const part = (y, ph, k, type) => {
    const cv = document.createElement('canvas');
    cv.width = Math.round(w * k); cv.height = Math.round(ph * k);
    const g = cv.getContext('2d');
    g.fillStyle = '#fff'; g.fillRect(0, 0, cv.width, cv.height);
    g.scale(k, k); g.drawImage(img, 0, -y);
    return { w: cv.width, h: cv.height, data: cv.toDataURL(type, 0.9).split(',')[1] };
  };
  return { w, h, cuts, part };
}
/** الورقة نفسها كصورة PNG (base64) */
const paperImage = async (html) => { const d = await drawPaper(html); return d.part(0, d.h, Math.min(2, 8000 / d.h), 'image/png').data; };

/** ملف PDF صفحاته صور JPEG: تظهر العربية كما في المعاينة على أي جهاز. A4 صفحات، و80 مم ورقة واحدة بطولها */
async function paperPdf(html, kind) {
  const d = await drawPaper(html), a4 = kind === 'A4', pw = a4 ? 595.28 : 226.77, m = a4 ? 28 : 8, sc = (pw - 2 * m) / d.w;
  const full = a4 ? Math.floor((841.89 - 2 * m) / sc) : d.h, objs = ['<</Type/Catalog/Pages 2 0 R>>', ''], kids = [];
  for (let y = 0; y < d.h;) {
    const fit = d.cuts.filter((c) => c > y && c <= y + full), ph = y + full >= d.h ? d.h - y : (fit.length ? Math.max.apply(null, fit) : y + full) - y;
    const p = d.part(y, ph, 2, 'image/jpeg'), bin = atob(p.data), H = a4 ? 841.89 : ph * sc + 2 * m, n = objs.length + 1;
    const draw = `q ${(d.w * sc).toFixed(2)} 0 0 ${(ph * sc).toFixed(2)} ${m} ${(H - m - ph * sc).toFixed(2)} cm /I Do Q`;
    objs.push(`<</Type/Page/Parent 2 0 R/MediaBox[0 0 ${pw} ${H.toFixed(2)}]/Resources<</XObject<</I ${n + 2} 0 R>>>>/Contents ${n + 1} 0 R>>`, `<</Length ${draw.length}>>stream\n${draw}\nendstream`,
      `<</Type/XObject/Subtype/Image/Width ${p.w}/Height ${p.h}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length ${bin.length}>>stream\n${bin}\nendstream`);
    kids.push(n + ' 0 R');
    y += ph;
  }
  objs[1] = `<</Type/Pages/Count ${kids.length}/Kids[${kids.join(' ')}]>>`;
  let out = '%PDF-1.4\n';
  const at = objs.map((o, i) => { const a = out.length; out += `${i + 1} 0 obj\n${o}\nendobj\n`; return a; }), x = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${at.map((a) => String(a).padStart(10, '0') + ' 00000 n \n').join('')}trailer<</Size ${objs.length + 1}/Root 1 0 R>>\nstartxref\n${x}\n%%EOF`;
  return btoa(out);
}

/** تصغير الورقة لتظهر كاملة على شاشة الهاتف */
function fitPaper(l) {
  const box = l.querySelector('[data-paper]'), p = box.firstElementChild, k = (box.clientWidth - 24) / p.offsetWidth;
  if (k < 1) p.style.zoom = k;
}
/** معاينة مستند مع أزراره. o: {title, file, html(kind), text(), phone, extra, refresh, kind} */
function preview(o) {
  const kind = o.a4 ? 'A4' : o.kind || store.get('paper', 'A4');
  const l = sheet(o.title, `${o.a4 ? '' : `<div class="bar"><div class="seg" data-glide="paper" role="group" aria-label="قياس الورق">${['A4', '80mm'].map((k) => `<button type="button" data-act="paper" data-k="${k}" class="${k === kind ? 'on' : ''}">${k === 'A4' ? 'A4' : '80 مم'}</button>`).join('')}</div></div>`}
    <div class="paper-wrap ${o.feed ? 'feed' : ''}" data-paper>${o.html(kind)}</div>
    <div class="btns">${btn('paper-print', icon('print') + ' طباعة A4', '', { k: 'A4' })}${o.a4 ? '' : btn('paper-print', icon('print') + ' طباعة 80 مم', '', { k: '80mm' })}${btn('paper-file', icon(NATIVE ? 'share' : 'file') + ' PDF', 'light', { k: 'pdf' })}${btn('paper-file', icon(NATIVE ? 'share' : 'file') + ' صورة', 'light', { k: 'png' })}${o.text ? btn('paper-text', icon('chat') + (o.phone ? ' واتساب' : NATIVE ? ' مشاركة نص' : ' نسخ النص'), 'light') : ''}</div>
    <div data-extra>${o.extra || ''}</div>`, { wide: true, refresh: o.refresh });
  l.o = o; l.kind = kind;
  fitPaper(l);
  return l;
}
actions.paper = (el, d) => {
  const l = el.closest('.sheet'); l.kind = d.k; store.set('paper', d.k);
  l.querySelector('[data-paper]').innerHTML = l.o.html(d.k);
  fitPaper(l);
  l.querySelectorAll('[data-act=paper]').forEach((b) => b.classList.toggle('on', b.dataset.k === d.k));
  glide(l);
};
actions['paper-print'] = (el, d) => { const o = el.closest('.sheet').o; return printPaper(o.html(d.k), d.k, o.file); };
/** ملف للحفظ على ويندوز، وللمشاركة (واتساب وغيره) على أندرويد */
actions['paper-file'] = async (el, d) => {
  const l = el.closest('.sheet'), html = l.o.html(l.kind), pdf = d.k === 'pdf', mime = pdf ? 'application/pdf' : 'image/png', name = `${l.o.file}.${d.k}`;
  const data = pdf ? await paperPdf(html, l.kind) : await paperImage(html);
  if (NATIVE) return NATIVE.shareFile(name, mime, data);
  if (await saveFile(name, data, mime, d.k)) toast(pdf ? 'حُفظ الملف ✓' : 'حُفظت الصورة ✓');
};
actions['paper-text'] = (el) => { const o = el.closest('.sheet').o; return o.phone ? whatsapp(o.phone, o.text()) : shareText(o.text()); };
