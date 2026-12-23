// البداية: الملخص والرسم والأسئلة السريعة، مركز التنبيهات، سعر الدولار والعملات، الحاسبة، تذكير المتأخرين، «ما الجديد».
'use strict';

// أسماء أنواع القيود كما تظهر في كل الكشوف
const JK = {
  sale: 'بيع', sale_return: 'مرتجع بيع', purchase: 'شراء', purchase_return: 'مرتجع شراء', payment: 'قبض', vendor_payment: 'دفع للمورد', debt: 'دين سابق', vendor_debt: 'دين سابق للمورد',
  expense: 'مصروف', income: 'إيراد', transfer: 'تحويل', exchange: 'تصريف', journal: 'قيد يدوي', salary: 'راتب', advance: 'سلفة', asset_buy: 'شراء أصل', depreciation: 'إهلاك', asset_dispose: 'بيع أصل',
  stock_open: 'رصيد افتتاحي', stock_adjust: 'تسوية مخزون', revalue: 'إعادة تقييم', assemble: 'تصنيع', disassemble: 'تفكيك', check: 'شيك', check_in: 'شيك وارد', check_out: 'شيك صادر', check_collect: 'تحصيل شيك', check_paid: 'صرف شيك', check_endorse: 'تجيير شيك', check_bounce: 'شيك مرتجع',
};

// ---------- لوحة البداية ----------
const PERIODS = [['today', 'اليوم'], ['week', '7 أيام'], ['month', '30 يوماً'], ['all', 'الكل']];
const periodFrom = (p) => ({ today: today(), week: daysAgo(6), month: daysAgo(29), all: '2000-01-01' }[p]);
const QUESTIONS = [['profit', 'كم ربحت اليوم؟'], ['boxes', 'كم في الصناديق؟'], ['debtors', 'من عليه ديون؟'], ['top', 'ما الأكثر مبيعاً؟'], ['dues', 'ما المستحق هذا الأسبوع؟']];

function chartHtml(rows) {
  const c = viewCur() || base(); // عمودان بعملة واحدة: مبيعات كل العملات بسعر اليوم
  const data = rows.map((r) => ({ at: r.at, a: allIn(r.total, c) || 0, b: allIn(r.in, c) || 0 }));
  const max = Math.max(...data.map((d) => Math.max(d.a, d.b)), 0);
  if (!max) return '<div class="empty">لا مبيعات في آخر 14 يوماً</div>';
  const step = Math.pow(10, Math.floor(Math.log10(max / 100))), top = [1, 2, 2.5, 5, 10].map((m) => m * step * 100).find((t) => t >= max);
  const W = 700, H = 210, L = 8, B = 26, T0 = 12, R = 74, h = H - B - T0, w = (W - L - R) / data.length, y = (x) => T0 + h - Math.max(0, x) / top * h;
  const short = (n) => { const x = n / 100; return x >= 1e6 ? fmtNum(x / 1e6, 1) + ' مليون' : x >= 1e4 ? fmtNum(x / 1e3, 1) + ' ألف' : fmtNum(x, 1); };
  const bar = (x, val, cls) => { const t = y(val), r = Math.min(4, T0 + h - t); return val > 0 ? `<path class="${cls}" d="M${x} ${T0 + h}V${t + r}q0 ${-r} ${r} ${-r}h${10 - 2 * r}q${r} 0 ${r} ${r}V${T0 + h}z"/>` : ''; };
  const label = (d) => `${dayStr(d.at)}: مبيعات ${fmtCur(d.a, c)}، دخل الصندوق ${fmtCur(d.b, c)}`;
  // من اليمين إلى اليسار: الأقدم يميناً، والمحور يميناً
  const cols = data.map((d, i) => {
    const x0 = W - R - (i + 1) * w, mid = x0 + w / 2;
    return `<g>${bar(mid + 1, d.a, 's1')}${bar(mid - 11, d.b, 's2')}${i % 2 === 0 ? `<text x="${mid}" y="${H - 8}" text-anchor="middle">${new Date(d.at).getDate()}/${new Date(d.at).getMonth() + 1}</text>` : ''}<rect class="hit" x="${x0}" y="0" width="${w}" height="${T0 + h}" tabindex="0" role="img" aria-label="${esc(label(d))}" data-tip="${esc(label(d))}"/></g>`;
  }).join('');
  const grid = [0, 0.5, 1].map((k) => `<line class="g" x1="${L}" x2="${W - R}" y1="${y(top * k)}" y2="${y(top * k)}"/><text x="${W - 4}" y="${y(top * k) + 4}" text-anchor="end" direction="ltr">${short(top * k)}</text>`).join('');
  return `<div class="legend"><i class="s1"></i>صافي المبيعات<i class="s2"></i>دخل الصندوق <span class="muted">(${esc(curName(c))})</span></div>
    <div class="tip muted" data-tipbox>مرّر على يوم لترى أرقامه</div><div class="chart"><svg viewBox="0 0 ${W} ${H}" role="group" aria-label="المبيعات ودخل الصندوق في آخر 14 يوماً">${grid}${cols}</svg></div>
    <details><summary class="small">الأرقام في جدول</summary>${tbl({ head: ['اليوم', 'المبيعات', 'دخل الصندوق'], rows: data.map((d) => [dayStr(d.at), raw(d.a, c), raw(d.b, c)]) })}</details>`;
}
['mouseover', 'focusin', 'click'].forEach((n) => document.addEventListener(n, (e) => { const t = e.target.dataset && e.target.dataset.tip; if (t) $('[data-tipbox]').textContent = t; }));

const dueRow = (x) => it({ act: 'party', id: x.customer, view: 'inst' }, `${x.payable ? 'قسط علينا لـ' : 'قسط على '}${esc(x.name)}`, `يستحق ${dayStr(x.due)}${x.due < dayStart() ? ' <span class="tag red">متأخر</span>' : ''}`, money(x.amount - (x.paid || 0), x.cur));
const checkRow = (x) => it({ act: 'go', page: 'money', tab: 'checks' }, `شيك ${x.incoming ? 'من' : 'إلى'} ${esc(x.party_name || '')}`, dots(esc(x.no), 'يستحق ' + dayStr(x.due)), money(x.amount, x.cur));
const partyRow = (c) => it({ act: 'party', id: c.id }, esc(c.name), esc(c.phone || ''), partyBal(c));

async function answer(q, d) {
  if (q === 'profit') {
    const t = await call('report', { name: 'income', from: today(), to: today() });
    return boxesHtml([['ربح اليوم الصافي', stack(t.report.net)], ['مبيعات اليوم', stack(d.today.total)], ['فواتير البيع اليوم', d.today.count]]);
  }
  if (q === 'boxes') return listOf(d.boxes, (b) => it({ act: 'report', name: 'ledger', account: b.id }, esc(b.name), b.bank ? 'بنك' : 'صندوق', signed(boxView(b))));
  if (q === 'debtors') return listOf(d.debtors, partyRow, 'لا ديون على الزبائن');
  if (q === 'top') return listOf(d.top_items, (x) => it({ act: 'item', id: x.item }, esc(x.name), 'الكمية ' + qtyStr(x.qty), money(x.revenue, x.cur)), 'لا مبيعات في هذه الفترة');
  const a = await call('alerts');
  return a.installments.length + a.checks.length ? `<div class="list">${a.installments.map(dueRow).join('')}${a.checks.map(checkRow).join('')}</div>` : '<div class="empty">لا أقساط ولا شيكات مستحقة خلال 7 أيام</div>';
}

PAGES.home = {
  title: 'البداية', short: 'البداية', live: true, show: () => !stockOnly(),
  async html() {
    const f = flt();
    if (!boss()) return myDay();
    const per = f.per || 'today';
    const d = await call('dashboard', { from: periodFrom(per) }), p = d.period;
    const chips = (list, on, act) => `<div class="chips" data-glide="${act}">${list.map(([k, t]) => `<button type="button" class="chip ${on === k ? 'on' : ''}" aria-pressed="${on === k}" data-act="${act}" data-k="${k}">${esc(t)}</button>`).join('')}</div>`;
    const warn = [
      d.review && it({ act: 'go', page: 'staff', tab: 'review' }, 'عمليات موظفين بانتظار مراجعتك', '', `<b>${d.review}</b>`),
      d.installments_due && it({ act: 'alerts' }, 'أقساط مستحقة خلال 7 أيام', '', `<b>${d.installments_due}</b>`),
      d.checks_due && it({ act: 'go', page: 'money', tab: 'checks' }, 'شيكات مستحقة خلال 7 أيام', '', `<b>${d.checks_due}</b>`),
      d.over_limit && it({ act: 'alerts' }, 'زبائن تجاوزوا سقف الدين', '', `<b>${d.over_limit}</b>`),
      d.low_stock && it({ act: 'report', name: 'low_stock' }, 'مواد قاربت على النفاد', '', `<b>${d.low_stock}</b>`),
      d.expiring && it({ act: 'report', name: 'expiry' }, 'مواد تنتهي صلاحيتها خلال شهر', '', `<b>${d.expiring}</b>`),
    ].filter(Boolean);
    const quick = [['sell', 'فاتورة بيع', 'sell-new', { mode: 'sale' }], ['stock', 'فاتورة شراء', 'sell-new', { mode: 'purchase' }], ['parties', 'قبض دين', 'pay-any', { kind: 'payment' }], ['money', 'مصروف', 'money-form', { kind: 'expense' }], ['coins', 'رصيد للصندوق', 'box-money', { kind: 'box_add' }], ['reports', 'التقارير', 'go', { page: 'reports' }]];
    return `${hero('في صناديقك الآن', total(d.boxes, (b) => b.total), btn('go', 'الصناديق', 'small glass', { page: 'money', tab: 'boxes' }), d.boxes)}
      <div class="quick">${quick.map(([i, t, a, at]) => `<button type="button" data-act="${a}" ${attrs(at)}>${icon(i)}${t}</button>`).join('')}</div>
      ${warn.length ? `<h3 class="sec">يحتاج انتباهك</h3><div class="list" style="margin-bottom:16px">${warn.join('')}</div>` : ''}
      ${chips(PERIODS, per, 'home-per')}
      ${boxesHtml([[`المبيعات (${p.count})`, stack(p.sales), 'hot'], ['صافي الربح', stack(p.profits)], ['المصاريف', stack(p.expenses)], ['المشتريات', stack(p.purchases)], ['لنا على الزبائن', stack(d.receivable)], ['علينا للموردين', stack(d.payable)]])}
      <div class="cols"><div><h3 class="sec">آخر 14 يوماً</h3><div class="card">${chartHtml(d.chart)}</div></div>
      <div><h3 class="sec">أكبر الديون</h3>${listOf(d.debtors, partyRow, 'لا ديون على الزبائن')}</div></div>
      <h3 class="sec">أسئلة سريعة</h3>${chips(QUESTIONS, f.ask, 'home-ask')}${f.ask ? await answer(f.ask, d) : ''}`;
  },
};
async function myDay() {
  const d = await call('dashboard'), r = d.rep;
  const open = noDebt() ? [] : await call('shifts', { open: true });
  return `<div class="quick">${[['sell', 'فاتورة بيع', 'sell-new', { mode: 'sale' }], ['parties', 'قبض دين', 'pay-any', { kind: 'payment' }], ['docs', 'فواتيري', 'go', { page: 'docs' }], ['money', open.length ? 'إغلاق الوردية' : 'فتح وردية', open.length ? 'shift-close' : 'shift-open', open.length ? { id: open[0].id } : {}]].map(([i, t, a, at]) => `<button type="button" data-act="${a}" ${attrs(at)}>${icon(i)}${t}</button>`).join('')}</div>
    ${boxesHtml([[`مبيعاتي اليوم (${d.today.count})`, stack(d.today.total), 'hot'], [`مبيعاتي هذا الشهر (${d.month.count})`, stack(d.month.total)], ['قبضتُ اليوم من الديون', stack(d.collected)], r && r.pct ? [`عمولتي هذا الشهر (${plain(r.pct)}%)`, stack(r.commission)] : null])}`;
}
actions['home-per'] = (el, d) => { flt().per = d.k; return render(); };
actions['home-ask'] = (el, d) => { flt().ask = flt().ask === d.k ? '' : d.k; return render(); };

// ---------- المزامنة ----------
actions.sync = async () => {
  if (S.st.role !== 'employee') return;
  toast('جارٍ المزامنة…');
  S.st = await call('sync', { day_start: dayStart() });
  await render();
  toast('تمت المزامنة ✓');
};

// ---------- التنبيهات ----------
async function loadAlerts() {
  if (!S.st || !S.st.setup || S.st.locked || !boss()) return;
  try {
    S.alerts = (await call('alerts')).count + S.st.review;
    const b = $('#bell');
    if (b) { b.textContent = S.alerts; b.hidden = !S.alerts; }
  } catch (_) { /* تُعاد بعد دقيقة */ }
}
actions.alerts = async () => {
  const a = await call('alerts');
  const part = (title, rows) => (rows.length ? `<h3 class="sec">${title} (${rows.length})</h3><div class="list">${rows.join('')}</div>` : '');
  const html = part('مراجعة الموظفين', S.st.review ? [it({ act: 'go', page: 'staff', tab: 'review' }, 'عمليات بانتظار مراجعتك', '', `<b>${S.st.review}</b>`)] : [])
    + part('أقساط مستحقة', a.installments.map(dueRow)) + part('شيكات مستحقة', a.checks.map(checkRow))
    + part('تجاوزوا سقف الدين', a.limits.map((x) => it({ act: 'party', id: x.id }, esc(x.name), 'السقف ' + money(x.limit, x.cur), money(x.balance, x.cur))))
    + part('مواد قاربت على النفاد', a.low.slice(0, 100).map((i) => it({ act: 'item', id: i.id }, esc(i.name), 'الحد الأدنى ' + qtyStr(i.min_qty), `${qtyStr(i.qty)} ${esc(i.unit)}`)))
    + part('تنتهي صلاحيتها قريباً', a.expiring.slice(0, 100).map((i) => it({ act: 'item', id: i.id }, esc(i.name), 'تنتهي ' + dateStr(i.expiry), `${qtyStr(i.qty)} ${esc(i.unit)}`)));
  sheet('التنبيهات', html || '<div class="empty">لا شيء يحتاج انتباهك</div>');
};

// ---------- سعر الدولار ----------
actions.rate = () => form({
  title: 'سعر الدولار بالليرة',
  fields: [{ id: 'rate', label: 'ليرة لكل دولار', t: 'amount', value: S.st.rate ? plain(S.st.rate) : '', hint: 'يُستعمل للتحويل في الفواتير الجديدة. الفواتير القديمة تبقى بسعرها.' }],
  buttons: btn('go', 'كل العملات', 'light', { page: 'money', tab: 'cur' }),
  save: async (v, l) => { await call('settings', { rate: v.rate }); await done('حُفظ السعر ✓', l); },
});

// ---------- الحاسبة ----------
const CALC = { e: '', done: false };
/** يحسب نصاً من أرقام و+ − × ÷ بأولوية الضرب والقسمة، دون eval */
function calcValue(text) {
  const t = text.replace(/[+\-×÷.]+$/, '').match(/\d*\.?\d+|[+\-×÷]/g) || [];
  if (!t.length) return 0;
  if (t[0] === '-') t.splice(0, 2, String(-t[1]));
  const terms = [+t[0]];
  for (let i = 1; i + 1 < t.length; i += 2) {
    const n = +t[i + 1];
    if (t[i] === '+') terms.push(n); else if (t[i] === '-') terms.push(-n);
    else terms.push(t[i] === '×' ? terms.pop() * n : terms.pop() / n);
  }
  return +sum(terms, (x) => x).toFixed(6);
}
function calcDraw() {
  const v = calcValue(CALC.e), o = $('.calc-out');
  if (!o) return;
  o.innerHTML = `<span>${esc(CALC.e || '0')}</span><b>${isFinite(v) ? fmtNum(v, 6) : 'لا يقسم على صفر'}</b>`;
  const from = curOf(CALC.cur) ? CALC.cur : 'USD', cents = Math.round(v * 100);
  $('[data-calc-fx]').innerHTML = `<div class="row" style="margin-bottom:6px"><span class="grow">هذا المبلغ بعملة</span><select class="f auto" data-change="calc-cur" aria-label="العملة">${options(CURS(), from)}</select></div>${isFinite(v) ? curs().filter((c) => c.code !== from).map((c) => { const x = conv(cents, from, c.code); return `<div class="tot"><span>${esc(c.name)}</span><b>${x === null ? 'بلا سعر' : raw(x, c.code)}</b></div>`; }).join('') : ''}`;
}
function calcKey(k) {
  if (k === 'C') CALC.e = ''; else if (k === '⌫') CALC.e = CALC.e.slice(0, -1);
  else if (k === '=') { const v = calcValue(CALC.e); CALC.e = isFinite(v) ? String(v) : ''; CALC.done = true; calcDraw(); return; }
  else if (/[+\-×÷]/.test(k)) { if (CALC.e || k === '-') CALC.e = CALC.e.replace(/[+\-×÷]$/, '') + k; }
  else CALC.e = (CALC.done && !/[+\-×÷]$/.test(CALC.e) ? '' : CALC.e) + k;
  CALC.done = false;
  calcDraw();
}
actions['calc-cur'] = (el) => { CALC.cur = el.value; calcDraw(); };
actions['calc-key'] = (el, d) => calcKey(d.k);
actions.calc = () => {
  if ($('.calc')) return closeSheet();
  sheet('حاسبة وتحويل عملة', `<div class="calc-out" role="status"></div><div class="calc">${['C', '⌫', '÷', '×', '7', '8', '9', '-', '4', '5', '6', '+', '1', '2', '3', '=', '0', '00', '.'].map((k) => `<button type="button" data-act="calc-key" data-k="${k}" class="${/[÷×+-]/.test(k) ? 'op' : k === '=' ? 'eq' : ''}">${k}</button>`).join('')}</div><div class="card" style="margin:12px 0 0" data-calc-fx></div>`);
  calcDraw();
};
KEYS.push((e) => {
  if (!layer() || !layer().querySelector('.calc') || e.ctrlKey) return false;
  const k = { '*': '×', '/': '÷', Enter: '=', Backspace: '⌫', Delete: 'C' }[e.key] || (/^[\d.+\-=]$/.test(toLatin(e.key)) ? toLatin(e.key) : '');
  if (!k || (e.key === 'Enter' && e.target.tagName === 'BUTTON')) return false;
  calcKey(k);
  return true;
});

// ---------- تذكير المتأخرين عبر واتساب ----------
const REMIND_TEXT = 'السلام عليكم {الاسم}،\nتذكير ودي من {المتجر} بمبلغ مستحق قدره {المبلغ} ({السبب}).\nنرجو التسديد عند الاستطاعة، وشكراً لتعاملكم معنا.';
const remindMsg = (c) => (S.st.remind_text || REMIND_TEXT).replace(/{الاسم}/g, c.name).replace(/{المبلغ}/g, textSums(c.total)).replace(/{السبب}/g, c.why).replace(/{المتجر}/g, S.st.shop_name);
const reminded = () => { const m = store.get('reminded', {}); return m.day === today() ? m.ids : []; };
actions.remind = async () => {
  const list = await call('report', { name: 'overdue', days: String(S.st.remind_days || 30) });
  const rows = Array.isArray(list.report) ? list.report : list.report.rows || [];
  const ids = reminded(), todo = rows.filter((c) => c.phone && ids.indexOf(c.id) < 0);
  const l = sheet('تذكير الزبائن المتأخرين', `<p class="muted">يفتح واتساب برسالة جاهزة لكل زبون، وتضغط أنت «إرسال». لا يُذكَّر الزبون مرتين في اليوم نفسه.</p>
    <div class="btns" style="margin:8px 0">${todo.length ? btn('remind-next', `أرسل إلى التالي: ${esc(todo[0].name)} (${todo.length})`) : ''}${mgr() ? btn('to-remind-set', 'النص والموعد', 'light') : ''}</div>
    ${listOf(rows, (c) => it({ act: 'party', id: c.id }, esc(c.name), dots(esc(c.phone || 'بلا هاتف'), esc(c.why), ids.indexOf(c.id) >= 0 ? '<span class="tag green">ذُكّر اليوم</span>' : ''), sumsHtml(c.total)), 'لا متأخرين')}`);
  l.todo = todo;
};
actions['remind-next'] = async (el) => {
  const c = el.closest('.sheet').todo[0];
  store.set('reminded', { day: today(), ids: reminded().concat(c.id) });
  await whatsapp(c.phone, remindMsg(c));
  closeSheet();
  await actions.remind();
};
actions['to-remind-set'] = () => go('settings', 'shop').then(() => actions['remind-set']());
async function remindersDue() {
  const st = S.st;
  if (!st || !st.setup || st.locked || !mgr() || !st.remind_on || layer() || store.get('remind_shown', '') === today()) return;
  const n = new Date();
  if (`${String(n.getHours()).padStart(2, '0')}:${String(n.getMinutes()).padStart(2, '0')}` < (st.remind_time || '10:00')) return;
  store.set('remind_shown', today());
  try {
    const r = await call('report', { name: 'overdue', days: String(st.remind_days || 30) }), rows = Array.isArray(r.report) ? r.report : r.report.rows || [];
    if (rows.some((c) => c.phone) && !layer()) await actions.remind();
  } catch (_) { /* غداً */ }
}

// ---------- الترحيب وما الجديد ----------
const NEWS = [
  { v: '1.0.0', list: ['أول إصدار مفتوح المصدر من محاسب: البيع والديون والأقساط والشيكات والمخزون والصناديق بكل العملات، بمزامنة بين جهاز المدير وأجهزة الموظفين.', 'يعمل كله بلا إنترنت ولا حساب: بياناتك على جهازك، والأجهزة تتزامن على الواي فاي مباشرة، والنسخ الاحتياطي في ملف تحفظه أنت.'] },
];
const newsHtml = () => NEWS.map((n) => `<h3 class="sec">الإصدار ${n.v}</h3><ul style="padding-right:20px">${n.list.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>`).join('');
function whatsNew() {
  const seen = store.get('seen', '');
  store.set('seen', S.st.version);
  if (S.st.setup && !S.st.locked && seen !== S.st.version && NEWS[0].v === S.st.version) sheet('ما الجديد؟', newsHtml() + btn('close', 'ابدأ', 'big'));
}
actions.news = () => sheet('الإصدارات', `<p class="muted">الإصدار الحالي ${esc(S.st.version)}</p>${newsHtml()}`);

function welcome() {
  store.set('seen', S.st.version);
  sheet('أهلاً بك في محاسب', `<p>ثلاث خطوات وتبدأ البيع:</p><ol style="padding-right:20px"><li>أضف موادك بأسعارها وكمياتها.</li><li>اكتب سعر الدولار من أعلى الشاشة.</li><li>احفظ نسخة احتياطية في ملف من «الإعدادات»، كل أسبوع.</li></ol>
    ${btn('go', 'أضف أول مادة', 'big', { page: 'stock' })}${btn('demo-load', 'جرّب ببيانات تجريبية', 'big light')}${btn('restore-file', 'عندي بيانات سابقة', 'big light')}`);
}
