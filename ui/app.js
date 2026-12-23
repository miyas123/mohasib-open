// محاسب — أساس الواجهة: الاتصال بالنواة، الأدوات، النوافذ والنماذج، الإطار والتنقل، الإعداد والدخول، الأحداث.
// بلا مكتبات. كل البيانات والقواعد والقيود في نواة Rust عبر call(). كل قسم في ملفه، ويسجّل نفسه في PAGES وactions.
'use strict';

const T = window.__TAURI__;
const NATIVE = window.MohasibAndroid; // الطباعة والمشاركة على أندرويد (scripts/MainActivity.kt)
let OS = 'web';

async function call(cmd, args = {}) {
  if (T) {
    try { return await T.core.invoke('call', { cmd, args }); }
    catch (e) { throw new Error(String(e && e.message || e)); }
  }
  const r = await fetch('/api/' + cmd, { method: 'POST', body: JSON.stringify(args) });
  const j = await r.json();
  if (!r.ok) throw new Error(j.error || 'خطأ');
  return j;
}

// ---------- أدوات ----------
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const attrs = (o) => Object.keys(o || {}).map((k) => `data-${k}="${esc(o[k])}"`).join(' ');
const byId = (list) => list.reduce((m, x) => { m[x.id] = x; return m; }, {});
const fmtNum = (n, d) => n.toLocaleString('en-US', { maximumFractionDigits: d });
const plain = (v) => fmtNum(v / 100, 2).replace(/,/g, '');
const qtyStr = (v) => fmtNum(v / 1000, 3);
const qtyPlain = (v) => qtyStr(v).replace(/,/g, '');
const when = (ms) => ms ? new Date(ms).toLocaleString('ar-SY-u-nu-latn', { day: 'numeric', month: 'numeric', year: 'numeric', hour: 'numeric', minute: '2-digit' }) : '—';
const dayStr = (ms) => ms ? new Date(ms).toLocaleDateString('ar-SY-u-nu-latn', { day: 'numeric', month: 'numeric', year: 'numeric' }) : '—';
/** تاريخ محفوظ 2026-12-22 للعرض: الشرطات تنعكس وسط النص العربي */
const dateStr = (s) => esc(String(s || '').replace(/-/g, '/'));
const toLatin = (s) => String(s).replace(/[\u0660-\u0669]/g, (d) => d.charCodeAt(0) - 0x660).replace(/[\u06f0-\u06f9]/g, (d) => d.charCodeAt(0) - 0x6f0).replace(/\u066b/g, '.').replace(/[\u066c,\s]/g, '');
const num = (s) => { const n = parseFloat(toLatin(s)); return isFinite(n) ? n : 0; };
const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const isoOf = (ms) => iso(new Date(ms));
const today = () => iso(new Date());
const daysAgo = (n) => isoOf(Date.now() - n * 86400000);
const monthIso = () => today().slice(0, 7);
const firstOfMonth = () => monthIso() + '-01';
function dayStart() { const d = new Date(); d.setHours(0, 0, 0, 0); return d.getTime(); }
const sum = (list, k) => list.reduce((a, x) => a + (typeof k === 'function' ? k(x) : x[k] || 0), 0);
const textOf = (html) => { const d = document.createElement('div'); d.innerHTML = html; return d.textContent; };
const isMobile = () => OS === 'android' || OS === 'ios';
const store = {
  get(k, def) { try { const v = JSON.parse(localStorage.getItem('mohasib_' + k)); return v == null ? def : v; } catch (_) { return def; } },
  set(k, v) { try { localStorage.setItem('mohasib_' + k, JSON.stringify(v)); } catch (_) { /* امتلأت الذاكرة أو مُنعت: لا يضيع شيء مهم */ } },
};

// ---------- الحالة ----------
const S = { st: null, page: '', tab: '', hist: [], flt: {}, gen: 0, lgen: 0, alerts: 0, setup: '' };
const PAGES = {};
const actions = {};

const mgr = () => !!(S.st && S.st.user && S.st.user.manager);   // كل الأوامر
const boss = () => !!(S.st && S.st.user && S.st.user.boss);     // يرى التكلفة والربح
const can = (p) => mgr() || boss() || (S.st.user.perms || []).indexOf(p) >= 0;
const multiWh = () => S.st.warehouses > 1;
const stockOnly = () => !boss() && S.st.staff_view === 'stock';
const noDebt = () => !boss() && S.st.staff_view === 'nodebt';

async function loadStatus() {
  S.st = await call('status', { day_start: dayStart() });
  S.st.remind_on = String(S.st.remind_on) === 'true'; // الإعدادات تُحفظ نصوصاً
  return S.st;
}

// ---------- المبالغ ----------
// كل مبلغ من النواة: {SYP: 1200, USD: 350} (×100، والصفر محذوف)، أو رقم مع عملته.
// VIEW: عملة العرض. فارغ = كل مبلغ بعملته. غير ذلك: يُحوَّل للعرض فقط بسعر اليوم، والحسابات نفسها لا تتغيّر
let VIEW = store.get('view', '');
const curs = () => (S.st && S.st.curs) || [];
const curOf = (code) => curs().find((c) => c.code === code);
const symOf = (code) => (curOf(code) || {}).symbol || code;
const curName = (code) => (curOf(code) || {}).name || code;
/** الإشارة ($ و€) قبل الرقم من اليسار، والرمز العربي بعده */
const isSign = (sym) => /^[^\u0600-\u06ff\w.]{1,2}$/.test(sym);
const isLtr = (cur) => !/[\u0600-\u06ff]/.test(symOf(cur));
const fmtCur = (v, cur) => { const y = symOf(cur), n = fmtNum(Math.abs(v) / 100, 2), m = v < 0 ? '-' : ''; return isSign(y) ? m + y + n : `${m}${n} ${y}`; };
/** المبلغ كما هو، معزولاً باتجاهه الصحيح داخل النص العربي */
const raw = (v, cur) => `<span class="m" dir="${isLtr(cur) ? 'ltr' : 'rtl'}">${esc(fmtCur(v, cur))}</span>`;
/** عملات المبلغ بترتيب عملات المحل، ثم ما حُذف منها */
const codes = (m) => { const has = Object.keys(m || {}).filter((c) => m[c]), mine = curs().map((c) => c.code); return mine.filter((c) => has.indexOf(c) >= 0).concat(has.filter((c) => mine.indexOf(c) < 0)); };
const none = (m) => !codes(m).length;
const one = (cur, v) => ({ [cur]: v || 0 });
const mapSums = (m, f) => codes(m).reduce((o, c) => { o[c] = f(m[c], c); return o; }, {});
const add = (...l) => l.reduce((o, m) => { codes(m).forEach((c) => { o[c] = (o[c] || 0) + m[c]; }); return o; }, {});
const neg = (m) => mapSums(m, (v) => -v);
const pos = (m) => mapSums(m, (v) => Math.max(v, 0));
/** مجموع سطور: f تعيد مبلغاً لكل سطر، أو اسم حقل عملته في cur */
const total = (list, f) => add(...list.map((x) => (typeof f === 'function' ? f(x) : one(x.cur, x[f]))));
const rawSums = (m) => codes(m).map((c) => raw(m[c], c)).join(' + ') || '0';
const textSums = (m) => codes(m).map((c) => fmtCur(m[c], c)).join(' + ') || '0';
/** كم وحدة من العملة في الدولار (0: لا سعر) */
const perUsd = (code) => (code === 'USD' ? 1 : ((curOf(code) || {}).per || 0) / 1e6);
function conv(v, from, to) {
  if (from === to) return v;
  const a = perUsd(from), b = perUsd(to);
  return a && b ? Math.round(v / a * b) : null;
}
/** مجموع عدة عملات بعملة واحدة بسعر اليوم. null إن نقص سعر إحداها */
const allIn = (m, to) => codes(m).reduce((a, c) => { const v = conv(m[c], c, to); return a === null || v === null ? null : a + v; }, 0);
/** العملة الأساسية: المجاميع الكبيرة تُعرض بها */
const base = () => (S.st.base_cur && curOf(S.st.base_cur) ? S.st.base_cur : 'SYP');
const viewCur = () => (VIEW && curOf(VIEW) && perUsd(VIEW) ? VIEW : '');
/** بعملة العرض، وما لا سعر له يبقى كما هو */
const viewed = (m) => { const to = viewCur(); return to ? add(...codes(m).map((c) => { const v = conv(m[c], c, to); return v === null ? one(c, m[c]) : one(to, v); })) : m || {}; };
const money = (v, cur) => sumsHtml(one(cur, v), cur);
const sumsHtml = (m, zero) => { const x = viewed(m), l = codes(x); return l.length ? l.map((c) => raw(x[c], c)).join(' + ') : zero ? raw(0, viewCur() || zero) : '0'; };
const signed = (m) => `<span class="${codes(m).some((c) => m[c] < 0) ? 'red' : ''}">${sumsHtml(m)}</span>`;
/** كل عملة في سطر (للبطاقات) */
const stack = (m) => { const x = viewed(m), l = codes(x); return (l.length ? l : [viewCur() || base()]).map((c) => `<b class="${x[c] < 0 ? 'red' : ''}">${raw(x[c] || 0, c)}</b>`).join(''); };
/** سعر العملة كما يُقال: 1$ = 120 ل.س */
const perText = (c) => (c.per ? `$1 = ${fmtNum(c.per / 1e6, c.per < 1e7 ? 4 : 2)} ${c.symbol}` : 'بلا سعر');
const perPlain = (per) => (per ? String(per / 1e6) : '');

/** شريط العملات: نصيب كل عملة من المجموع بسعر اليوم. لون العملة ثابت لها أينما ظهرت */
const curKey = (c) => { const i = curs().findIndex((x) => x.code === c); return i >= 0 && i < 5 ? 'k' + i : 'k9'; };
function strip(m) {
  const l = codes(m).filter((c) => m[c] > 0), w = l.map((c) => conv(m[c], c, 'USD') || 0), all = sum(w, (x) => x);
  return `${all ? `<div class="strip" aria-hidden="true">${l.map((c, i) => (w[i] ? `<i class="${curKey(c)}" style="flex:${Math.max(w[i] / all, 0.01).toFixed(4)} 1 0"></i>` : '')).join('')}</div>` : ''}<div class="held">${codes(m).map((c) => `<span><i class="dot ${curKey(c)}"></i>${raw(m[c], c)}</span>`).join('') || '<span>لا نقد بعد</span>'}</div>`;
}
/** لوحة المجموع: بالعملة الأساسية كبيراً، وتحته الشريط */
/** قيمة الصندوق بعملة أخرى: بسعر اليوم، أو بسعر يوم التسجيل إن كان ثابتاً (held من النواة) */
const boxIn = (b, to) => (b.held && b.held[to] !== undefined ? b.held[to] : allIn(b.total, to));
const boxView = (b) => { const to = viewCur(), v = to && b.held ? boxIn(b, to) : null; return v === null ? b.total : one(to, v); };
/** boxes: الصناديق إن كان المجموع مجموعها */
function hero(label, m, more = '', boxes) {
  const to = viewCur() || base(), v = boxes ? boxes.reduce((a, b) => { const x = boxIn(b, to); return a === null || x === null ? null : a + x; }, 0) : allIn(m, to);
  return `<section class="hero"><div class="row"><span class="sub grow">${label}</span>${more}</div><div class="sum" data-roll="hero" data-v="${v === null ? '' : v}" data-c="${to}">${v === null ? rawSums(m) : raw(v, to)}</div>${codes(m).length > 1 && v !== null ? `<div class="sub">محوّلة إلى ${esc(curName(to))} بسعر اليوم${boxes && boxes.some((b) => b.held && !none(b.total)) ? '، والثابت منها بسعر تسجيله' : ''}</div>` : ''}${strip(m)}</section>`;
}

// ---------- أيقونات ----------
const ICON = {
  home: 'M3 11l9-8 9 8M5 9.5V20h5v-6h4v6h5V9.5', sell: 'M3 4h2.5L8 15h9.5L20 7H6.2M9.5 19.5h.01M16.5 19.5h.01', docs: 'M6 3h9l4 4v14H6zM9.5 9h6M9.5 13h6M9.5 17h4',
  parties: 'M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM2 21c0-4 3-6 7-6s7 2 7 6M16 3.3a4 4 0 0 1 0 7.4M18.5 15.3C21 16 22 18 22 21', money: 'M3 8h18v12H3zM5 8l2-4h10l2 4M16 14h2',
  stock: 'M3 8l9-5 9 5v8l-9 5-9-5zM3 8l9 5 9-5M12 13v8', books: 'M12 6c-2-1.5-5-2-8-2v14c3 0 6 .5 8 2 2-1.5 5-2 8-2V4c-3 0-6 .5-8 2zM12 6v14', reports: 'M4 4v16h16M8.5 16v-4M12.5 16V8M16.5 16v-6',
  staff: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 21c0-4 3.5-6 8-6s8 2 8 6', settings: 'M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4zM12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.100 2.100M16.600 16.600l2.100 2.100M18.7 5.3l-2.100 2.100M7.4 16.600l-2.100 2.100',
  menu: 'M4 6h16M4 12h16M4 18h16', bell: 'M6 16v-5a6 6 0 1 1 12 0v5l2 2H4zM10 21h4', calc: 'M5 3h14v18H5zM8 7h8M8 12h.01M12 12h.01M16 12h.01M8 16.5h.01M12 16.5h.01M16 16.5h.01',
  sync: 'M4 12a8 8 0 0 1 14-5.3L20 9M20 4v5h-5M20 12a8 8 0 0 1-14 5.3L4 15M4 20v-5h5', out: 'M10 4H5v16h5M15 8l4 4-4 4M19 12H9', back: 'M9 5l7 7-7 7', scan: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M8 8v8M12 8v8M16 8v8',
  print: 'M7 9V3h10v6M7 17H4V9h16v8h-3M7 14h10v7H7z', share: 'M12 15V3M8 7l4-4 4 4M5 12v9h14v-9', edit: 'M4 20h4L19 9l-4-4L4 16zM13 7l4 4', trash: 'M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14', plus: 'M12 5v14M5 12h14', note: 'M5 4h14v11l-5 5H5zM14 20v-5h5M9 9h6M9 13h3',
  swap: 'M4 8h15l-4-4M20 16H5l4 4', sun: 'M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4', moon: 'M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z', coins: 'M9 14a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11zM14.8 9.7a5.5 5.5 0 1 1-5.100 5.100',
  chat: 'M4 20l1.5-4A8 8 0 1 1 9 19z', file: 'M6 3h8l4 4v14H6zM14 3v4h4M12 11v6M9 14.5l3 3 3-3', lock: 'M6 11h12v10H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11',
};
const icon = (k) => `<svg class="ic" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICON[k]}"/></svg>`;

// ---------- رسائل ونوافذ ----------
function toast(msg, err) {
  const t = $('#toast');
  t.hidden = true; void t.offsetWidth; // تبدأ الحركة من جديد مع كل رسالة
  t.textContent = msg; t.className = err ? 'err' : ''; t.hidden = false;
  // العدّ بعد ستة إطارات: المتصفح يجهّز بضعة إطارات قبل أن يظهر أولها، فعلى هاتف بطيء كانت تختفي قبل أن تُرى
  const n = toast.n = (toast.n || 0) + 1;
  clearTimeout(toast.h);
  const wait = (left) => { if (n !== toast.n) return; if (left) requestAnimationFrame(() => wait(left - 1)); else toast.h = setTimeout(() => (t.hidden = true), err ? 5000 : 2200); };
  wait(6);
}

// ---------- الحركة ----------
const still = document.documentElement.classList;
const calm = () => still.contains('still') || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
/** جهاز لا يلحق بالحركة (مرتان متتاليتان فيهما إطار أطول من 120 مللي ثانية) تتوقف عنده حتى يُعاد فتح البرنامج */
function pace() {
  if (calm()) return;
  let last = 0, worst = 0, end = 0, n = 0;
  const step = (t) => {
    if (document.hidden) return;
    if (++n < 3) end = t + 300; else worst = Math.max(worst, t - last); // أول إطارين فيهما بناء الصفحة نفسها
    last = t;
    if (t < end) return requestAnimationFrame(step);
    pace.slow = worst > 120 ? (pace.slow || 0) + 1 : 0;
    if (pace.slow > 1) still.add('still');
  };
  requestAnimationFrame(step);
}
const MARKS = {}, ROLL = {};
/** العلامة تحت المختار تنزلق من مكانها السابق. تُرسم داخل العنصر .on لكل [data-glide] */
function glide(root) {
  root.querySelectorAll('[data-glide]').forEach((box) => {
    const on = box.querySelector('.on'), k = box.dataset.glide;
    box.querySelectorAll('.mark').forEach((m) => { if (m.parentNode !== on) { m.parentNode.classList.remove('has'); m.remove(); } });
    if (!on) { delete MARKS[k]; return; }
    let i = on.querySelector('.mark');
    if (!i) { i = document.createElement('i'); i.className = 'mark'; on.appendChild(i); on.classList.add('has'); }
    const now = { x: on.offsetLeft - box.offsetLeft, y: on.offsetTop - box.offsetTop, w: on.offsetWidth, h: on.offsetHeight }, was = MARKS[k]; // نسبة إلى الصندوق: ما فوقه قد يطول أو يقصر
    MARKS[k] = now;
    if (!was || !now.w || !was.w || calm() || (was.x === now.x && was.y === now.y) || !i.animate) return;
    i.animate([{ transform: `translate(${was.x + was.w - now.x - now.w}px, ${was.y - now.y}px) scale(${was.w / now.w}, ${was.h / now.h})` }, { transform: 'none' }], { duration: 260, easing: 'cubic-bezier(.2,.8,.2,1)' });
  });
}
/** الأرقام الكبيرة تعدّ من قيمتها السابقة إلى الجديدة */
function roll(root) {
  root.querySelectorAll('[data-roll]').forEach((el) => {
    const d = el.dataset, k = d.roll + d.c, to = +d.v, from = ROLL[k] || 0;
    if (d.v === '') return;
    ROLL[k] = to;
    if (from === to || calm()) return;
    const t0 = Date.now();
    const step = () => {
      if (!el.isConnected) return;
      const p = Math.min(1, (Date.now() - t0) / 550), v = from + (to - from) * (1 - Math.pow(1 - p, 3));
      el.innerHTML = raw(p < 1 ? Math.round(v / 100) * 100 : to, d.c);
      if (p < 1) requestAnimationFrame(step);
    };
    step();
  });
}

/** ينفّذ ويعرض الخطأ بالعربية بدل أن يضيع */
async function run(fn) {
  try { return await fn(); } catch (e) { toast(e && e.message || String(e), true); }
}

const layer = () => $('#sheets').lastElementChild;

/** نافذة فوق ما هو مفتوح. o: {wide, refresh} — refresh تعيد رسم النافذة بعد حفظ ما فُتح فوقها */
function sheet(title, html, o = {}) {
  const l = document.createElement('div');
  l.className = 'sheet';
  l.innerHTML = `<div class="sheet-box ${o.wide ? 'wide' : ''}" role="dialog" aria-modal="true" aria-label="${esc(title)}">
    <h2><span>${esc(title)}</span><button type="button" class="x" data-act="close" aria-label="إغلاق">×</button></h2><div class="sheet-body">${html}</div></div>`;
  l.refresh = o.refresh;
  l.back = document.activeElement;
  $('#sheets').appendChild(l);
  pace();
  glide(l);
  const f = l.querySelector('[data-autofocus]') || (isMobile() ? null : l.querySelector('input.f:not([readonly]):not([type=date]), textarea.f'));
  if (f) f.focus(); else { const x = l.querySelector('.x'); if (!isMobile()) x.focus(); }
  return l;
}
function closeSheet(l) {
  l = l || layer();
  if (!l) return;
  l.remove();
  if (!calm() && !document.hidden) { // تخرج النافذة بحركة، وقد أُغلقت فعلاً
    const ghost = l.cloneNode(true);
    ghost.className += ' leaving'; ghost.setAttribute('aria-hidden', 'true');
    ghost.querySelectorAll('[id],[data-f]').forEach((e) => { e.removeAttribute('id'); e.removeAttribute('data-f'); });
    document.body.appendChild(ghost);
    setTimeout(() => ghost.remove(), 170);
  }
  if (l.onclose) l.onclose();
  if (!layer() && l.back && l.back.isConnected && !isMobile()) l.back.focus();
}
function closeAll() { while (layer()) closeSheet(); }

/** سؤال تأكيد. يعيد true إن وافق */
function ask(text, ok = 'نعم', danger = true) {
  return new Promise((resolve) => {
    const l = sheet('تأكيد', `<p>${esc(text)}</p><div class="btns"><button type="button" class="btn ${danger ? 'danger' : ''}" data-act="ask-ok" data-autofocus>${esc(ok)}</button><button type="button" class="btn light" data-act="close">رجوع</button></div>`);
    l.onclose = () => resolve(false);
    l.yes = () => { l.onclose = null; closeSheet(l); resolve(true); };
  });
}
actions['ask-ok'] = () => layer().yes();
actions.close = () => closeSheet();

/** أوامر ترفضها النواة مع سبب يمكن تجاوزه بعد السؤال: المخزون أو الصندوق السالب للجميع، وسقف الدين والبيع بخسارة للمدير */
async function forced(cmd, args) {
  try { return await call(cmd, args); } catch (e) {
    if ((boss() ? /^(سقف الدين|البيع بخسارة|سيصبح (المخزون|الصندوق) سالباً)/ : /^سيصبح (المخزون|الصندوق) سالباً/).test(e.message) && await ask(e.message + '. هل تتابع؟', 'تابع')) return call(cmd, Object.assign({}, args, { force: true }));
    throw e;
  }
}

/** بعد أي حفظ: يغلق النافذة، ويحدّث ما تحتها والصفحة */
async function done(msg, l) {
  if (l !== null) closeSheet(l);
  await loadStatus();
  if (layer() && layer().refresh) await layer().refresh();
  await render();
  if (msg) toast(msg);
  loadAlerts();
}

// ---------- النماذج ----------
const CURS = () => curs().map((c) => ({ id: c.code, name: c.name }));
/** ربط الدين بالدولار: يُسجَّل بالدولار فيتغير بالليرة مع سعره، أو بعملة أخرى فيبقى ثابتاً بها */
const LINK = () => [{ id: 'USD', name: 'يتغير مع سعر الدولار' }].concat(CURS().filter((c) => c.id !== 'USD').map((c) => ({ id: c.id, name: `ثابت بـ${c.name} بسعر يوم التسجيل` })));
const linkName = (code) => (LINK().find((x) => x.id === code) || { name: code ? 'بـ' + curName(code) : 'كل دين بعملته كما كُتب' }).name;
/** قائمة عملات المحل، وفي آخرها «عملة أخرى» تفتح كل عملات العالم (للمدير) */
const curOptions = (sel, empty) => { const l = CURS(); if (sel && !curOf(sel)) l.push({ id: sel, name: sel }); return options(mgr() ? l.concat({ id: '+', name: 'عملة أخرى…' }) : l, sel, empty); };
const options = (list, sel, empty) => (empty !== undefined ? `<option value="">${esc(empty)}</option>` : '') + list.map((o) => `<option value="${esc(o.id)}" ${String(o.id) === String(sel == null ? '' : sel) ? 'selected' : ''}>${esc(o.name)}</option>`).join('');

/** حقل: {id, label, t: text|amount|qty|int|date|month|time|tel|pin|area|check|select|cur|sums|party|item|html, value, list, empty, hint, half, ph} */
function fieldHtml(f) {
  if (!f) return '';
  if (f.t === 'html') return `<div class="full">${f.html}</div>`;
  const v = f.value == null ? '' : f.value;
  const at = `id="f-${f.id}" data-f="${f.id}"`;
  if (f.t === 'check') return `<label class="check full"><input type="checkbox" ${at} ${v ? 'checked' : ''}><span>${esc(f.label)}${f.hint ? `<small>${f.hint}</small>` : ''}</span></label>`;
  const ph = f.ph ? `placeholder="${esc(f.ph)}"` : '';
  let el;
  if (f.t === 'select') el = `<select class="f" ${at}>${options(f.list, v, f.empty)}</select>`;
  else if (f.t === 'cur') el = `<select class="f" data-cur ${at}>${curOptions(v || (f.empty === undefined ? base() : ''), f.empty)}</select>`;
  else if (f.t === 'sums') el = `<div data-sums="${f.id}">${(f.value || [base()]).map(sumRow).join('')}</div>${btn('sum-add', icon('plus') + ' عملة أخرى', 'small light')}`;
  else if (f.t === 'area') el = `<textarea class="f" ${at} ${ph} rows="${f.rows || 2}">${esc(v)}</textarea>`;
  else if (f.t === 'party' || f.t === 'item') el = `<button type="button" class="f pickbtn" data-act="field-pick" data-t="${f.t}" data-kind="${esc(f.kind || '')}" data-empty="${esc(f.empty || '')}" data-title="${esc(f.label)}">${esc(f.text || f.empty || 'اختر…')}</button><input type="hidden" ${at} value="${esc(v)}">`;
  else {
    const kind = { amount: `inputmode="decimal" autocomplete="off" ${ph || 'placeholder="0"'}`, qty: `inputmode="decimal" autocomplete="off" ${ph || 'placeholder="0"'}`, int: `inputmode="numeric" autocomplete="off" ${ph}`, date: 'type="date"', month: 'type="month"', time: 'type="time"', tel: `type="tel" ${ph}`, pin: `type="password" inputmode="numeric" autocomplete="new-password" maxlength="8" ${ph}` }[f.t] || `autocomplete="off" ${ph}`;
    el = `<input class="f ${/amount|qty|int|tel|pin/.test(f.t || '') ? 'num' : ''}" ${at} ${kind} value="${esc(v)}">${f.after || ''}`;
    if (f.after) el = `<div class="withbtn">${el}</div>`;
  }
  return `<div class="${f.half ? 'half' : 'full'}"><label class="l" for="f-${f.id}">${esc(f.label)}</label>${el}${f.hint ? `<small class="hint">${f.hint}</small>` : ''}</div>`;
}

/** مبلغ بعدة عملات: سطر لكل عملة */
const sumRow = (cur) => `<div class="sumrow"><input class="f num" data-sum inputmode="decimal" autocomplete="off" placeholder="0" aria-label="المبلغ"><select class="f" data-cur aria-label="العملة">${curOptions(cur)}</select></div>`;
actions['sum-add'] = (el) => {
  const box = el.previousElementSibling, used = Array.from(box.querySelectorAll('select')).map((x) => x.value), next = curs().find((c) => used.indexOf(c.code) < 0);
  box.insertAdjacentHTML('beforeend', sumRow(next ? next.code : base()));
  const s = box.lastElementChild.querySelector('select');
  if (!next && mgr()) return otherCur(s);
};

function formValues(l) {
  const v = {};
  l.querySelectorAll('[data-sums]').forEach((e) => {
    const m = v[e.dataset.sums] = {};
    e.querySelectorAll('.sumrow').forEach((r) => { const c = r.querySelector('select').value, n = r.querySelector('input').value.trim(); if (n) m[c] = m[c] ? String(num(m[c]) + num(n)) : n; });
  });
  l.querySelectorAll('[data-f]').forEach((e) => { v[e.dataset.f] = e.type === 'checkbox' ? e.checked : e.value.trim(); });
  return v;
}

/** نموذج في نافذة. o: {title, fields, ok, save(v, l), change(v, l), top, buttons, wide, danger} */
function form(o) {
  const l = sheet(o.title, `<form class="fg" novalidate>${o.top ? `<div class="full">${o.top}</div>` : ''}${o.fields.map(fieldHtml).join('')}<div class="full out" data-out></div>
    <div class="full btns"><button class="btn ${o.danger ? 'danger' : ''}" type="submit">${esc(o.ok || 'حفظ')}</button>${o.buttons || ''}</div></form>`, o);
  l.save = o.save;
  l.change = o.change;
  if (o.change) o.change(formValues(l), l);
  return l;
}
const out = (l, html) => { l.querySelector('[data-out]').innerHTML = html; };

document.addEventListener('submit', (e) => {
  e.preventDefault();
  const l = e.target.closest('.sheet') || e.target;
  const save = l.save || e.target.save;
  if (!save || l.busy) return; // ضغطة ثانية أثناء الحفظ لا تسجّل العملية مرتين
  l.busy = true;
  const b = e.target.querySelector('[type=submit]');
  if (b) b.disabled = true;
  run(() => save(formValues(l), l)).then(() => { l.busy = false; if (b) b.disabled = false; });
});

/** اختيار من قائمة ببحث. o: {title, load(q), row(r), top}. يعيد ما اختير، أو undefined إن أُغلقت */
function pick(o) {
  return new Promise((resolve) => {
    const l = sheet(o.title, `<input class="f" type="search" data-picksearch placeholder="${esc(o.ph || 'ابحث…')}" aria-label="بحث" autocomplete="off" ${isMobile() ? '' : 'data-autofocus'}>${o.top || ''}<div class="list" data-picklist></div>`);
    l.onclose = () => resolve(undefined);
    l.choose = (r) => { l.onclose = null; closeSheet(l); resolve(r); };
    l.fill = async (q) => {
      const g = l.g = (l.g || 0) + 1;
      const rows = await o.load(q);
      if (g !== l.g) return;
      l.rows = rows.slice(0, 150);
      l.querySelector('[data-picklist]').innerHTML = l.rows.map((r, i) => `<button type="button" class="it" data-act="pick-row" data-i="${i}">${o.row(r)}</button>`).join('') || '<div class="empty">لا نتائج</div>';
    };
    run(() => l.fill(''));
  });
}
actions['pick-row'] = (el, d) => { const l = el.closest('.sheet'); l.choose(l.rows[+d.i]); };

/** اختيار طرف. o: {kind, title, none: نص «بلا طرف»}. يعيد الطرف، أو null لـ «بلا طرف» */
function pickParty(o = {}) {
  const p = pick({
    title: o.title || (o.kind === 'vendor' ? 'اختر المورد' : 'اختر الزبون'), ph: 'الاسم أو الهاتف',
    top: `<div class="btns" style="margin-bottom:8px">${o.none ? `<button type="button" class="btn light" data-act="pick-none">${esc(o.none)}</button>` : ''}<button type="button" class="btn light" data-act="pick-new" data-kind="${esc(o.kind || 'customer')}">${icon('plus')} جديد</button></div>`,
    load: async (q) => (await call('customers', { q, kind: o.kind || '' })).list,
    row: (c) => `<span class="grow"><span class="name">${esc(c.name)}</span><small>${esc(c.phone || '')}</small></span><span class="end">${partyBal(c)}</span>`,
  });
  return p;
}
actions['pick-none'] = (el) => el.closest('.sheet').choose(null);
actions['pick-new'] = (el, d) => {
  const l = el.closest('.sheet');
  partyForm({ kind: d.kind, name: l.querySelector('[data-picksearch]').value }, (c) => l.choose(c));
};

function pickItem(o = {}) {
  return pick({
    title: o.title || 'اختر المادة', ph: 'الاسم أو الباركود', load: (q) => call('items', { q }),
    row: (i) => `<span class="grow"><span class="name">${esc(i.name)}</span><small>${esc(i.category || '')} ${esc(i.barcode || '')}</small></span><span class="end"><small>${qtyStr(i.qty)} ${esc(i.unit)}</small></span>`,
  });
}

actions['field-pick'] = async (el, d) => {
  const r = d.t === 'item' ? await pickItem({ title: d.title }) : await pickParty({ kind: d.kind, title: d.title, none: d.empty });
  if (r === undefined) return;
  el.textContent = r ? r.name : d.empty;
  el.nextElementSibling.value = r ? r.id : '';
  const l = el.closest('.sheet');
  if (l && l.change) l.change(formValues(l), l, r);
};

/** «عملة أخرى»: تُختار من كل عملات العالم وتُضاف إلى عملات المحل */
async function otherCur(sel) {
  sel.value = sel.dataset.was || (sel.options[0] || {}).value;
  const code = await pickCur();
  if (!code) return;
  if (!Array.from(sel.options).some((o) => o.value === code)) sel.insertBefore(new Option(curName(code), code), sel.lastElementChild);
  sel.value = code;
  ['input', 'change'].forEach((n) => sel.dispatchEvent(new Event(n, { bubbles: true })));
}
const curRow = (c) => `<span class="coin" aria-hidden="true">${esc(c.symbol.length > 4 ? c.code : c.symbol)}</span><span class="grow"><span class="name">${esc(c.name)}</span><small dir="ltr">${esc(c.code)}</small></span>`;
async function pickCur() {
  const r = await call('currencies'), q0 = (x) => x.toLowerCase().replace(/[أإآ]/g, 'ا').replace(/ة/g, 'ه');
  const c = await pick({
    title: 'اختر العملة', ph: 'اسم العملة أو البلد أو الرمز',
    load: async (q) => r.all.filter((x) => q0(x.name + ' ' + x.code + ' ' + x.symbol).indexOf(q0(q.trim())) >= 0),
    row: (x) => `${curRow(x)}<span class="end">${x.live ? `<small dir="ltr">$1 = ${fmtNum(x.live / 1e6, x.live < 1e7 ? 4 : 2)}</small>` : ''}${curOf(x.code) ? '<br><span class="tag green">في محلك</span>' : ''}</span>`,
  });
  return c ? enableCur(c) : '';
}
/** يضيف عملة إلى المحل بسعر السوق. بلا إنترنت يُكتب سعرها. يعيد رمزها أو فارغاً */
async function enableCur(c) {
  if (curOf(c.code)) return c.code;
  if (!c.live) return new Promise((resolve) => curForm(c, resolve));
  await call('currency_save', { code: c.code, auto: true });
  await loadStatus();
  toast(`أُضيفت ${c.name} بسعر السوق ✓`);
  return c.code;
}

// حقول مشتركة (تُطلب قوائمها عند الحاجة)
async function boxField(label = 'الصندوق', o = {}) {
  const boxes = await call('boxes');
  return Object.assign({ id: 'cash', label, t: 'select', list: boxes, empty: 'حسب العملة', value: S.st.user.cash }, o);
}
async function whField(label = 'المستودع', o = {}) {
  if (!multiWh()) return null;
  return Object.assign({ id: 'wh', label, t: 'select', list: await call('warehouses'), value: S.st.user.wh || 'main' }, o);
}

// ---------- قوائم وجداول ----------
/** سطر في قائمة: at = خصائص data-*، ويصبح زراً إن كان له act */
const it = (at, main, sub, end, cls = '') => at && at.act
  ? `<button type="button" class="it ${cls}" ${attrs(at)}><span class="grow"><span class="name">${main}</span>${sub ? `<small>${sub}</small>` : ''}</span>${end ? `<span class="end">${end}</span>` : ''}</button>`
  : `<div class="it ${cls}"><span class="grow"><span class="name">${main}</span>${sub ? `<small>${sub}</small>` : ''}</span>${end ? `<span class="end">${end}</span>` : ''}</div>`;
const listOf = (rows, fn, empty = 'لا شيء هنا بعد') => rows.length ? `<div class="list">${rows.map(fn).join('')}</div>` : `<div class="empty">${esc(empty)}</div>`;
const dots = (...a) => a.filter(Boolean).join(' · ');
const btn = (act, text, cls = '', at = {}) => `<button type="button" class="btn ${cls}" data-act="${act}" ${attrs(at)}>${text}</button>`;

// خلية مبلغ في جدول: تُعرض بعملة العرض (كل عملة في سطر)، وتُصدَّر رقماً في عمود لكل عملة
const M = (v, cur) => ({ s: one(cur, v) });
const MS = (m) => ({ s: m || {} });
const isSums = (c) => !!(c && c.s !== undefined);
const cellHtml = (c) => (isSums(c) ? codes(viewed(c.s)).map((k) => { const v = viewed(c.s)[k]; return `<span class="m ${v < 0 ? 'red' : ''}" dir="${isLtr(k) ? 'ltr' : 'rtl'}">${esc(fmtCur(v, k))}</span>`; }).join('') || '—' : c == null ? '' : c);
const cellCsv = (c) => (c == null ? '' : textOf(String(c)));
/** يفرد أعمدة المبالغ لإكسل: عمود لكل عملة ظهرت فيه */
function plainTable(t) {
  const rows = t.rows.map((r) => r.cells || r), all = t.foot ? rows.concat([t.foot]) : rows;
  const cols = t.head.map((_, i) => (all.some((r) => isSums(r[i])) ? codes(add(...all.map((r) => (isSums(r[i]) ? mapSums(viewed(r[i].s), () => 1) : {})))) : null));
  const flat = (r) => r.reduce((o, c, i) => o.concat(!cols[i] ? [cellCsv(c)] : cols[i].length ? cols[i].map((k) => (isSums(c) ? plain(viewed(c.s)[k] || 0) : cellCsv(c))) : ['0']), []);
  return { title: t.title, head: t.head.reduce((o, h, i) => o.concat(cols[i] && cols[i].length ? cols[i].map((k) => `${h} ${symOf(k)}`) : [h]), []), rows: rows.map(flat), foot: t.foot && flat(t.foot) };
}

function tbl(t) {
  const tr = (r, tag) => `<tr>${r.map((c) => `<${tag}>${cellHtml(c)}</${tag}>`).join('')}</tr>`;
  return `${t.title ? `<h3 class="sec">${esc(t.title)}</h3>` : ''}<div class="tblwrap"><table class="tbl"><thead>${tr(t.head.map(esc), 'th')}</thead><tbody>${t.rows.map((r) => (r.act ? `<tr class="link" tabindex="0" ${attrs(r.act)}>${r.cells.map((c) => `<td>${cellHtml(c)}</td>`).join('')}</tr>` : tr(r.cells || r, 'td'))).join('') || `<tr><td colspan="${t.head.length}" class="muted">لا بيانات</td></tr>`}</tbody>${t.foot ? `<tfoot>${tr(t.foot, 'td')}</tfoot>` : ''}</table></div>`;
}
/** أرقام مختصرة: [العنوان، القيمة، hot]. القيمة نص أو ناتج stack() */
const boxesHtml = (list) => `<div class="kpis">${list.filter(Boolean).map((b) => `<div class="kpi ${b[2] || ''}"><span>${esc(b[0])}</span>${/^<b/.test(b[1]) ? b[1] : `<b>${b[1]}</b>`}</div>`).join('')}</div>`;

function csvText(tables) {
  const q = (v) => { const s = String(v == null ? '' : v); return /[",;\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : /^[=+@]|^-[^\d.]/.test(s) ? `'${s}` : s; }; // نص يبدأ بـ = يراه إكسل معادلة
  return '\ufeff' + tables.map(plainTable).map((t) => [t.title ? [t.title] : null, t.head].concat(t.rows, t.foot ? [t.foot] : []).filter(Boolean).map((r) => r.map(q).join(',')).join('\r\n')).join('\r\n\r\n');
}
const b64 = (text) => { const bytes = new TextEncoder().encode(text); let bin = ''; for (let i = 0; i < bytes.length; i += 8192) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 8192)); return btoa(bin); };
async function saveCsv(name, tables) {
  if (await saveFile(`${name}-${today()}.csv`, b64(csvText(tables)), 'text/csv', 'csv')) toast('حُفظ الملف ✓');
}

// ---------- الإطار والتنقل ----------
const NAV = ['home', 'sell', 'docs', 'parties', 'money', 'stock', 'books', 'reports', 'staff', 'settings'];
const visible = (k) => { const p = PAGES[k]; return p && (!p.show || p.show()); };
/** مرشحات القسم الحالي (بحث، تاريخ…) تبقى حتى يُغلق البرنامج */
const flt = () => { const k = S.page + '/' + S.tab; return S.flt[k] || (S.flt[k] = {}); };

function go(page, tab, f) {
  if (S.page && (S.page !== page || (tab && S.tab !== tab))) S.hist.push([S.page, S.tab]);
  if (S.hist.length > 30) S.hist.shift();
  S.page = page; S.tab = tab || '';
  if (f) S.flt[page + '/' + S.tab] = f;
  document.body.classList.remove('menu');
  closeAll();
  return render();
}
actions.go = (el, d) => go(d.page, d.tab);
actions.tab = (el, d) => { S.hist.push([S.page, S.tab]); S.tab = d.tab; return render(); };
actions.menu = () => { document.body.classList.toggle('menu'); };
actions['view-cur'] = (el) => { VIEW = el.value; store.set('view', VIEW); if (VIEW && !viewCur()) toast('اكتب سعر هذه العملة أولاً لتُحوَّل المبالغ', true); return render(); };
/** auto: كما في الجهاز. يبقى الاختيار على هذا الجهاز وحده */
function theme(t) {
  if (t) store.set('theme', t);
  const v = store.get('theme', 'auto');
  document.documentElement.classList.toggle('dark', v === 'dark' || (v === 'auto' && window.matchMedia('(prefers-color-scheme: dark)').matches));
}
actions.theme = () => { theme(document.documentElement.classList.contains('dark') ? 'light' : 'dark'); return render(); };
actions['rejected-ok'] = async () => { await call('rejected_clear'); await loadStatus(); return render(); };
actions.logout = async () => { S.st = await call('logout', { day_start: dayStart() }); closeAll(); newUser(); return render(); };
/** ما اختاره من كان قبله لا يبقى لمن دخل بعده */
const newUser = () => { S.hist = []; S.flt = {}; S.page = ''; };

function backupOld() {
  if (!mgr()) return false;
  if (!S.st.last_backup) return S.st.today.count > 0;
  return Date.now() - S.st.last_backup > 7 * 86400000;
}

function syncBadge() {
  const st = S.st;
  const pill = (cls, text, act = 'sync') => `<button type="button" class="pill ${cls}" data-act="${act}" aria-label="${act === 'sync' ? 'المزامنة' : 'النسخ الاحتياطي'}">${text}</button>`;
  if (st.role === 'employee') {
    if (st.syncing) return pill('', `${icon('sync')}<span>مزامنة…</span>`);
    if (st.sync_error) return pill('warn', `${icon('sync')}<span>غير متصل${st.pending ? ' · ' + st.pending : ''}</span>`);
    if (st.pending) return pill('', `${icon('sync')}<span>${st.pending} بانتظار الإرسال</span>`);
    return pill('ok', `${icon('sync')}<span>متزامن</span>`);
  }
  if (!mgr()) return '';
  return backupOld() ? pill('warn', `${icon('file')}<span class="wide-only">احفظ نسخة احتياطية</span>`, 'to-backup') : '';
}
actions['to-backup'] = () => go('settings', 'backup');

function shell() {
  const st = S.st, u = st.user, p = PAGES[S.page];
  const rate = st.rate ? `<i>$1 = </i>${fmtNum(st.rate / 100, 2)}<i> ${esc(symOf('SYP'))}</i>` : 'سعر الدولار؟', dark = document.documentElement.classList.contains('dark');
  const seg = `<select class="viewsel" data-change="view-cur" aria-label="عملة العرض" title="عملة العرض">${options(CURS().map((c) => ({ id: c.id, name: 'كله بـ' + c.name })), VIEW, 'كل مبلغ بعملته')}</select>`;
  $('#topbar').innerHTML = `<h1><span class="wide-only">${esc(p.title)}</span><span class="narrow-only">${esc(p.short)}</span></h1>
    <button type="button" class="rate" data-act="rate" ${mgr() ? '' : 'disabled'} title="سعر الدولار" aria-label="سعر الدولار"><span class="m" dir="ltr">${rate}</span></button>
    <span class="wide-only">${seg}</span>
    <button type="button" class="ib" data-act="calc" aria-label="حاسبة (F10)" title="حاسبة (F10)">${icon('calc')}</button>
    ${boss() ? `<button type="button" class="ib" data-act="alerts" aria-label="التنبيهات" title="التنبيهات">${icon('bell')}<b id="bell" ${S.alerts ? '' : 'hidden'}>${S.alerts}</b></button>` : ''}
    <span id="syncb">${syncBadge()}</span>`;
  const groups = NAV.filter(visible).map((k) => `<button type="button" data-act="go" data-page="${k}" class="${S.page === k ? 'on' : ''}" ${S.page === k ? 'aria-current="page"' : ''}>${icon(k)}<span>${esc(PAGES[k].name || PAGES[k].short)}</span></button>`).join('');
  $('#side').innerHTML = `<div class="brand"><img src="logo.svg" alt=""><div><strong>${esc(st.shop_name || 'محاسب')}</strong><small>محاسب ${esc(st.version)}</small></div></div>
    <div class="nav" data-glide="side">${groups}</div>
    <div class="who"><div class="narrow-only">${seg}</div>
      <div class="row"><span class="grow"><strong>${esc(u.name)}</strong><small>${u.boss ? 'مدير' : 'موظف'}</small></span>
      <button type="button" class="ib" data-act="theme" aria-label="${dark ? 'الوضع الفاتح' : 'الوضع الداكن'}" title="${dark ? 'الوضع الفاتح' : 'الوضع الداكن'}">${icon(dark ? 'sun' : 'moon')}</button>
      ${st.has_users || st.owner_pin ? `<button type="button" class="ib" data-act="${u.id || st.owner_pin ? 'logout' : 'login-open'}" aria-label="${u.id || st.owner_pin ? 'خروج' : 'دخول'}" title="${u.id || st.owner_pin ? 'خروج' : 'دخول موظف'}">${icon(u.id || st.owner_pin ? 'out' : 'lock')}</button>` : ''}</div></div>`;
  const quick = ['home', 'parties', 'sell', 'stock'].filter(visible);
  $('#tabs').innerHTML = quick.map((k) => `<button type="button" data-act="go" data-page="${k}" class="${S.page === k ? 'on' : ''} ${k === 'sell' ? 'main' : ''}">${icon(k)}<span>${esc(PAGES[k].short)}</span></button>`).join('') + `<button type="button" data-act="menu" class="${quick.indexOf(S.page) < 0 ? 'on' : ''}">${icon('menu')}<span>المزيد</span></button>`;
  glide($('#side'));
}

/** يرسم الصفحة الحالية. صفحة بطيئة لا تُرسم فوق صفحة انتقل إليها المستخدم بعدها */
async function render() {
  const g = ++S.gen;
  if (!S.st.setup || S.st.locked) {
    $('#app').hidden = true; $('#full').hidden = false;
    const html = S.st.setup ? await loginHtml() : setupHtml();
    if (g === S.gen) { $('#full').innerHTML = html; pace(); }
    return;
  }
  $('#full').hidden = true; $('#full').innerHTML = ''; $('#app').hidden = false;
  if (!visible(S.page)) { S.page = NAV.filter(visible)[0]; S.tab = ''; }
  const p = PAGES[S.page];
  const tabs = p.tabs ? p.tabs() : [];
  if (tabs.length && !tabs.some((t) => t[0] === S.tab)) S.tab = tabs[0][0];
  shell();
  const v = $('#view'), key = S.page + '/' + S.tab, same = v.dataset.key === key;
  let html, list = '';
  try {
    html = await p.html(S.tab);
    if (g !== S.gen) return;
    if (p.list && /id="list"/.test(html)) list = await p.list(S.tab);
  } catch (e) { html = `<div class="empty red">${esc(e.message || e)}</div>`; }
  if (g !== S.gen) return;
  S.lgen++;
  const at = v.scrollTop;
  v.dataset.key = key;
  v.className = p.cls || '';
  if (!same) { void v.offsetWidth; v.classList.add('enter'); pace(); }
  const bad = S.st.rejected || [];
  v.innerHTML = (bad.length ? `<div class="note bad"><b>رفض جهاز المدير عمليات سجّلتها هنا:</b><ul style="margin:4px 0;padding-right:20px">${bad.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>${btn('rejected-ok', 'فهمت', 'small')}</div>` : '') + (tabs.length > 1 ? `<div class="chips subs" role="tablist" data-glide="${S.page}">${tabs.map(([k, t]) => `<button type="button" role="tab" aria-selected="${S.tab === k}" class="chip ${S.tab === k ? 'on' : ''}" data-act="tab" data-tab="${k}">${esc(t)}</button>`).join('')}</div>` : '') + html;
  const el = $('#list');
  if (el) el.innerHTML = list;
  v.scrollTop = same ? at : 0;
  const on = v.querySelector('.subs .on');
  if (on && on.scrollIntoView) on.parentNode.scrollLeft = on.offsetLeft - on.parentNode.offsetWidth / 2;
  glide(v); roll(v);
  if (p.after) p.after(S.tab);
}

/** يعيد القائمة وحدها (البحث والمرشحات)، فلا يضيع مكان الكتابة */
async function refreshList() {
  const p = PAGES[S.page], g = ++S.lgen, key = S.page + '/' + S.tab;
  if (!p || !p.list || !$('#list')) return;
  const html = await p.list(S.tab);
  if (g === S.lgen && key === S.page + '/' + S.tab && $('#list')) $('#list').innerHTML = html;
}
const search = (ph, k = 'q') => `<input class="f" type="search" data-filter="${k}" value="${esc(flt()[k] || '')}" placeholder="${esc(ph)}" aria-label="${esc(ph)}" autocomplete="off">`;
const fsel = (k, list, label, empty) => `<select class="f auto" data-filter="${k}" aria-label="${esc(label)}">${options(list, flt()[k], empty)}</select>`;
const fdate = (k, label, def) => `<label class="fd">${label}<input class="f" type="date" data-filter="${k}" value="${esc(flt()[k] === undefined ? def || '' : flt()[k])}"></label>`;

// ---------- الإعداد الأول والدخول ----------
function setupHtml() {
  const back = btn('setup-mode', 'رجوع', 'light', { mode: '' });
  const box = (h) => `<div class="gate"><div class="gate-box">${h}</div></div>`;
  if (S.setup === 'manager') {
    return box(`<h1>جهاز المدير</h1><p class="muted">يحفظ كل بيانات المحل، وتتصل به أجهزة الموظفين.</p>
      <form class="fg" id="setup-form">${[{ id: 'shop', label: 'اسم المحل', ph: 'مثال: محل الأمل' }, { id: 'me', label: 'اسمك', ph: 'مثال: أبو أحمد' }].map(fieldHtml).join('')}
      <div class="full btns"><button class="btn" type="submit">ابدأ</button>${back}</div></form>`);
  }
  if (S.setup === 'employee') {
    return box(`<h1>جهاز موظف</h1><p class="muted">على جهاز المدير: الإعدادات ← الأجهزة ← ربط جهاز موظف، ثم امسح الرمز هنا. لا يلزم أي حساب.</p>
      <form class="fg" id="setup-form">${fieldHtml({ id: 'me', label: 'اسمك', ph: 'مثال: سامر' })}
      ${T && isMobile() ? `<div class="full">${btn('scan-pair', icon('scan') + ' امسح الرمز بالكاميرا', 'big')}</div>` : ''}
      ${fieldHtml({ id: 'code', label: 'رمز الربط (انسخه من جهاز المدير)', t: 'area', ph: 'MH…' })}
      <div class="full btns"><button class="btn" type="submit">اربط</button>${back}</div></form>`);
  }
  return box(`<img class="logo" src="logo.svg" alt=""><h1>محاسب</h1><p class="muted">البيع والديون والمخزون والحسابات لمحلك</p>
    ${btn('setup-mode', 'هذا جهاز المدير', 'big', { mode: 'manager' })}${btn('setup-mode', 'هذا جهاز موظف', 'big light', { mode: 'employee' })}
    <h3 class="sec">عندك بيانات سابقة؟</h3>${btn('restore-file', 'استعادة من ملف', 'big light')}
    <p class="muted small">الإصدار ${esc(S.st.version)}</p>`);
}
actions['setup-mode'] = async (el, d) => {
  S.setup = d.mode;
  await render();
  const f = $('#setup-form');
  if (!f) return;
  const i = f.querySelector('input'); if (i && !isMobile()) i.focus();
  f.save = S.setup === 'manager' ? async (v) => {
    S.st = await call('setup_manager', { shop_name: v.shop, name: v.me, day_start: dayStart() });
    S.page = 'home'; await render(); welcome();
  } : async (v) => {
    if (!v.me) throw new Error('اكتب اسمك');
    toast('جارٍ الربط…');
    S.st = await call('pair_join', { code: v.code, name: v.me, day_start: dayStart() });
    S.page = S.st.locked ? '' : 'sell'; await boot(); toast('تم الربط ✓'); actions.guide();
  };
};
actions['scan-pair'] = async () => { const c = await scan(['QR_CODE']); if (c) { $('#f-code').value = c; toast('قُرئ الرمز ✓'); } };

const PIN = { v: '', who: null };
async function loginHtml(close) {
  const users = await call('users');
  const all = S.st.role === 'manager' ? [{ id: '', name: S.st.device_name, owner: true }].concat(users) : users;
  if (PIN.who === null || !all.some((u) => u.id === PIN.who)) PIN.who = all.length ? all[0].id : '';
  return `<div class="gate"><div class="gate-box login"><img class="logo" src="logo.svg" alt=""><h1>${esc(S.st.shop_name || 'محاسب')}</h1>
    <div class="users" role="radiogroup" aria-label="من أنت؟">${all.map((u) => `<button type="button" role="radio" aria-checked="${u.id === PIN.who}" class="chip ${u.id === PIN.who ? 'on' : ''}" data-act="login-who" data-id="${esc(u.id)}">${esc(u.name)}${u.owner ? ' (المدير)' : ''}</button>`).join('')}</div>
    <div class="pins" aria-label="رمز الدخول">${pinDots()}</div>
    <div class="keypad">${['1', '2', '3', '4', '5', '6', '7', '8', '9', '⌫', '0', 'دخول'].map((k) => `<button type="button" data-act="pin" data-k="${k}" class="${k === 'دخول' ? 'ok' : ''}">${k}</button>`).join('')}</div>
    ${close ? btn('login-close', 'رجوع', 'light') : ''}</div></div>`;
}
const pinDots = () => Array.from({ length: Math.max(4, PIN.v.length) }, (_, i) => `<i class="${i < PIN.v.length ? 'on' : ''}"></i>`).join('');
const pinOpen = () => !$('#full').hidden && !!$('.pins');
async function pinKey(k) {
  if (k === '⌫') PIN.v = PIN.v.slice(0, -1);
  else if (k !== 'دخول') { if (PIN.v.length < 8) PIN.v += k; }
  else {
    const pin = PIN.v; PIN.v = '';
    $('.pins').innerHTML = pinDots();
    try { S.st = await call('login', { staff: PIN.who, pin, day_start: dayStart() }); }
    catch (e) { const d = $('.pins'); d.classList.remove('no'); void d.offsetWidth; d.classList.add('no'); throw e; }
    newUser();
    return boot();
  }
  $('.pins').innerHTML = pinDots();
}
actions.pin = (el, d) => pinKey(d.k);
actions['login-who'] = async (el, d) => { PIN.who = d.id; PIN.v = ''; $('#full').innerHTML = await loginHtml(!S.st.locked); };
actions['login-open'] = async () => { PIN.v = ''; const h = await loginHtml(true); $('#app').hidden = true; $('#full').hidden = false; $('#full').innerHTML = h; };
actions['login-close'] = () => render();

// ---------- الملفات والكاميرا والروابط ----------
async function saveFile(name, data, mime, ext) {
  if (T) {
    const filters = isMobile() ? [{ name, extensions: [mime] }] : [{ name: ext.toUpperCase(), extensions: [ext] }];
    let path;
    try { path = await T.core.invoke('plugin:dialog|save', { options: { defaultPath: name, filters } }); }
    catch (e) { if (/cancel/i.test(String(e))) return false; throw e; }
    if (!path) return false;
    await T.core.invoke('write_file', { path: String(path), data });
  } else {
    const bin = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([bin], { type: mime })); a.download = name; a.click();
  }
  return true;
}

/** يختار ملفاً ويعيد محتواه base64 (فارغ: أُلغي) */
async function openFile() {
  if (T) {
    let path;
    try { path = await T.core.invoke('plugin:dialog|open', { options: { multiple: false, directory: false } }); }
    catch (e) { if (/cancel/i.test(String(e))) return ''; throw e; }
    return path ? T.core.invoke('read_file', { path: String(path) }) : '';
  }
  return new Promise((resolve) => {
    const inp = $('#filepick');
    inp.value = '';
    inp.onchange = () => {
      if (!inp.files[0]) return resolve('');
      const r = new FileReader();
      r.onload = () => resolve(String(r.result).split(',')[1] || '');
      r.readAsDataURL(inp.files[0]);
    };
    inp.click();
  });
}

let scanning = false;
async function scan(formats) {
  if (!T || !isMobile()) throw new Error('المسح بالكاميرا يعمل على الهاتف. على الحاسوب استخدم قارئ باركود');
  const bs = T.barcodeScanner;
  let r;
  scanning = true;
  document.body.style.pointerEvents = 'none'; // لمس صورة الكاميرا يصل إلى أزرار البرنامج تحتها
  try {
    if (bs) {
      let p = await bs.checkPermissions();
      if (p !== 'granted') p = await bs.requestPermissions();
      if (p !== 'granted') throw new Error('اسمح للبرنامج باستخدام الكاميرا');
      r = await bs.scan({ formats, windowed: false });
    } else {
      r = await T.core.invoke('plugin:barcode-scanner|scan', { formats, windowed: false });
    }
  } catch (e) {
    if (/cancelled/.test(e && e.message || e)) return ''; // زر الرجوع
    throw e;
  } finally { scanning = false; document.body.style.pointerEvents = ''; }
  return r && r.content ? r.content : '';
}
const BARCODES = ['EAN_13', 'EAN_8', 'UPC_A', 'UPC_E', 'CODE_128', 'CODE_39', 'QR_CODE'];
const scanBtn = (act, at) => (T && isMobile() ? `<button type="button" class="btn light" data-act="${act}" ${attrs(at)} aria-label="مسح بالكاميرا">${icon('scan')}</button>` : '');

function openUrl(url) {
  if (NATIVE) { if (!NATIVE.openUrl(url)) toast('لا يوجد تطبيق يفتح هذا الرابط', true); return; }
  if (T) return T.core.invoke('open_url', { url });
  window.open(url, '_blank', 'noopener');
}
/** رقم سوري محلي أو دولي كما يريده واتساب */
function waPhone(p) {
  let n = toLatin(p || '').replace(/\D/g, '').replace(/^00/, '');
  if (/^09\d{8}$/.test(n)) n = '963' + n.slice(1); else if (/^9\d{8}$/.test(n)) n = '963' + n;
  return n;
}
const whatsapp = (phone, text) => openUrl(`https://wa.me/${waPhone(phone)}?text=${encodeURIComponent(text)}`);
async function copyText(t) {
  try { await navigator.clipboard.writeText(t); }
  catch (_) {
    const a = document.createElement('textarea');
    a.value = t; document.body.appendChild(a); a.select(); document.execCommand('copy'); a.remove();
  }
  toast('نُسخ ✓');
}
function shareText(t) {
  if (NATIVE) return NATIVE.shareText(t);
  return copyText(t);
}
actions.copy = (el, d) => copyText(d.text || $(d.from).textContent);
actions.wa = (el, d) => whatsapp(d.phone, d.text || '');

// ---------- الأحداث ----------
/** زر الرجوع في أندرويد (scripts/MainActivity.kt). false: لا شيء مفتوح */
function goBack() {
  if (scanning) {
    // الإضافة لا تزيل كاميرا لم يكتمل فتحها فتبقى فوق البرنامج: يُعاد الإلغاء حتى بعد أن تفتح
    const cancel = () => T.core.invoke('plugin:barcode-scanner|cancel');
    cancel();
    for (let s = 1; s <= 15; s++) setTimeout(() => scanning || cancel(), s * 1000);
  } else if (layer()) closeSheet();
  else if (document.body.classList.contains('menu')) document.body.classList.remove('menu');
  else if (!S.st || S.st.locked) return false;
  else if (!S.st.setup) { if (!S.setup) return false; actions['setup-mode'](null, { mode: '' }); }
  else if (pinOpen()) render();
  else if (S.page === 'sell' && document.body.classList.contains('show-cart')) document.body.classList.remove('show-cart');
  else if (S.hist.length) { const h = S.hist.pop(); S.page = h[0]; S.tab = h[1]; run(render); }
  else return false;
  return true;
}

document.addEventListener('click', (e) => {
  const el = e.target.closest('[data-act]');
  if (el && actions[el.dataset.act]) {
    e.preventDefault();
    if (el.busy) return; // ضغطة مزدوجة لا تكرر العملية
    el.busy = true;
    run(() => actions[el.dataset.act](el, el.dataset)).then(() => { el.busy = false; });
    return;
  }
  if (e.target.classList.contains('sheet') && !e.target.querySelector('form')) closeSheet(e.target); // نموذج مكتوب لا يضيع بضغطة خارجه
});

let timer;
const later = (fn, ms = 200) => { clearTimeout(timer); timer = setTimeout(() => run(fn), ms); };
function onEdit(e) {
  const el = e.target;
  if (el.dataset.cur !== undefined) {
    if (el.value === '+') { if (e.type === 'change') run(() => otherCur(el)); return; }
    if (e.type === 'change') el.dataset.was = el.value;
  }
  if (el.dataset.filter && el.closest('#view')) {
    if (e.type === 'input' && !/search|text/.test(el.type)) return; // التاريخ والقوائم عند اختيارها
    flt()[el.dataset.filter] = el.type === 'checkbox' ? el.checked : el.value;
    later(refreshList, e.type === 'input' ? 200 : 0);
    return;
  }
  if (el.dataset.picksearch !== undefined) { if (e.type === 'input') { const l = el.closest('.sheet'); later(() => l.fill(el.value)); } return; }
  if (el.dataset.change && e.type === 'change') { run(() => actions[el.dataset.change](el, el.dataset)); return; }
  if (el.dataset.input && e.type === 'input') { actions[el.dataset.input](el, el.dataset); return; }
  const l = el.closest('.sheet');
  if (l && l.change && el.dataset.f) run(() => l.change(formValues(l), l));
}
document.addEventListener('focusin', (e) => { const d = e.target.dataset; if (d && d.cur !== undefined && e.target.value !== '+') d.was = e.target.value; });
document.addEventListener('input', onEdit);
document.addEventListener('change', onEdit);

const KEYS = []; // اختصارات الأقسام: دالة تعيد true إن استعملت المفتاح
document.addEventListener('keydown', (e) => {
  if (pinOpen()) {
    if (/^[0-9]$/.test(e.key)) run(() => pinKey(e.key)); else if (e.key === 'Backspace') run(() => pinKey('⌫')); else if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') run(() => pinKey('دخول'));
    return;
  }
  if (e.key === 'Escape' && layer()) { e.preventDefault(); closeSheet(); return; }
  if (e.key === 'Enter' && e.target.dataset.picksearch !== undefined) {
    e.preventDefault(); clearTimeout(timer);
    const l = e.target.closest('.sheet');
    run(async () => { await l.fill(e.target.value); if (l.rows.length) l.choose(l.rows[0]); });
    return;
  }
  if (e.key === 'Enter' && e.target.classList.contains('link')) { e.target.click(); return; }
  if (e.key === 'F10') { e.preventDefault(); actions.calc(); return; }
  if (KEYS.some((f) => f(e))) e.preventDefault();
});

// تحديث دوري: حالة المزامنة، والبيانات الجديدة القادمة من الأجهزة الأخرى
let lastSeen = '';
async function poll() {
  if (!S.st || !S.st.setup || S.st.locked) return;
  try {
    const st = await loadStatus();
    if (st.locked) return render();
    if ($('#syncb')) $('#syncb').innerHTML = syncBadge();
    const sig = `${st.last_sync}|${st.today.count}|${st.review}|${st.rate}|${st.curs.map((c) => c.per)}`;
    const typing = document.activeElement && /INPUT|TEXTAREA|SELECT/.test(document.activeElement.tagName);
    if (sig !== lastSeen && !layer() && !typing && !pinOpen() && !document.body.classList.contains('menu') && PAGES[S.page] && PAGES[S.page].live) {
      lastSeen = sig;
      await render();
    }
  } catch (_) { /* يُعاد بعد قليل */ }
}

/** بعد الإعداد أو الدخول: يجلب ما تحتاجه كل الشاشات ثم يرسم */
async function boot() {
  if (S.st.setup && !S.st.locked) {
    if (!S.page) S.page = visible('home') ? 'home' : NAV.filter(visible)[0];
  }
  await render();
  loadAlerts();
}

async function start() {
  try {
    if (T) OS = await T.core.invoke('os');
    document.body.classList.add('os-' + OS);
    theme();
    await loadStatus();
    await boot();
    whatsNew();
    setInterval(poll, 5000);
    setInterval(loadAlerts, 60000);
    setInterval(remindersDue, 60000);
    setTimeout(remindersDue, 4000);
  } catch (e) {
    $('#full').innerHTML = `<div class="gate"><div class="gate-box red">تعذر تشغيل البرنامج: ${esc(e && e.message || e)}</div></div>`;
  }
}
window.addEventListener('load', start);
