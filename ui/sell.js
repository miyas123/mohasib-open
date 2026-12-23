// نقطة البيع: فاتورة بيع أو شراء، مرتجع بلا فاتورة، عرض سعر، طلبية شراء. كل الأرقام من النواة (sale_calc).
'use strict';

const MODES = [
  { id: 'sale', name: 'فاتورة بيع', save: 'حفظ الفاتورة' }, { id: 'purchase', name: 'فاتورة شراء', save: 'حفظ الشراء', buy: true, need: 'purchase' },
  { id: 'ret', name: 'مرتجع بيع', save: 'حفظ المرتجع', need: 'return' }, { id: 'ret_buy', name: 'مرتجع شراء', save: 'حفظ المرتجع', buy: true, need: 'purchase' },
  { id: 'quote', name: 'عرض سعر', save: 'حفظ العرض', quote: true }, { id: 'order', name: 'طلبية شراء', save: 'حفظ الطلبية', buy: true, quote: true, need: 'purchase' },
];
const newCart = (mode = 'sale') => ({ mode, lines: [], party: null, debt: false, cur: S.st ? S.st.doc_cur || '' : '', tax_pct: mode === 'sale' && S.st ? S.st.tax_pct || '' : '', open: {} });
let CART = null;       // السلة الحالية، وتُحفظ على الجهاز فلا تضيع إن أُغلق البرنامج
let CALC_RES = null;   // آخر حساب من النواة
let GOODS = {};        // المواد المعروضة حسب معرّفها
let saving = false;

const mode = () => MODES.find((m) => m.id === CART.mode) || MODES[0];
const keepCart = () => store.set('cart', CART.lines.length || CART.replaces ? CART : null);
const heldCarts = () => store.get('held', []);
const canPrice = () => mode().buy || can('price');
const canDisc = () => mode().buy || can('discount');

/** ما يُرسل إلى النواة. الحقول الفارغة تأخذ قيمتها هناك (السعر من شريحة الزبون، الموعد اليوم…) */
function cartArgs() {
  const m = mode(), c = CART;
  const a = { buy: !!m.buy, lines: c.lines.map((l) => ({ item: l.item.id, qty: l.qty, price: l.price || '', pack: !!l.pack, disc: l.disc || '', note: l.note || '' })), debt: !m.quote && !!c.debt };
  if (c.party) a[m.buy ? 'vendor' : 'customer'] = c.party.id;
  ['cur', 'disc', 'disc_cur', 'tax_pct', 'ship', 'ship_cur', 'pay_cur', 'note', 'rep', 'date', 'wh', 'cash', 'rate', 'quote', 'replaces'].forEach((k) => { if (c[k]) a[k] = c[k]; });
  if (c.tier && !m.buy) a.tier = +c.tier;
  if (c.debt) ['paid', 'credit_cur'].forEach((k) => { if (c[k]) a[k] = c[k]; });
  if (c.debt && c.inst_count) a.inst = { count: c.inst_count, every: c.inst_every || '', first_due: c.inst_first || '' };
  return a;
}

// ---------- الرسم ----------
PAGES.sell = {
  title: 'نقطة البيع', short: 'بيع', cls: 'pos', show: () => !stockOnly(),
  async html() {
    if (!CART) CART = store.get('cart', null) || newCart();
    if (mode().need && !can(mode().need)) CART = newCart();
    const [cats, boxes, whs, reps] = await Promise.all([call('categories'), call('boxes'), multiWh() ? call('warehouses') : [], call('staff_names')]);
    S.pos = { boxes, whs, reps };
    await calcCart();
    const f = flt();
    return `<section class="pos-items" aria-label="المواد"><div class="bar"><input class="f" type="search" id="pos-q" data-input="pos-search" value="" placeholder="ابحث بالاسم أو الرمز، أو امسح الباركود${isMobile() ? '' : ' ثم Enter (F2)'}" aria-label="بحث عن مادة" autocomplete="off">${scanBtn('pos-scan')}${mgr() ? btn('item-form', icon('plus') + ' مادة', 'light', { from: 'pos' }) : ''}</div>
      ${cats.length ? `<div class="chips subs" data-glide="cat">${[''].concat(cats).map((c) => `<button type="button" class="chip ${(f.cat || '') === c ? 'on' : ''}" data-act="pos-cat" data-c="${esc(c)}">${esc(c || 'الكل')}</button>`).join('')}</div>` : ''}
      <div id="goods">${await goodsHtml('')}</div></section><section class="pos-cart" id="cart" aria-label="الفاتورة">${cartHtml()}</section>
      <button type="button" class="pos-go" data-act="pos-show">${goBar()}</button>`;
  },
  after() { if (!isMobile() && !layer() && window.innerWidth >= 900) $('#pos-q').focus(); },
};

async function goodsHtml(q) {
  const cat = flt().cat;
  const all = (await call('items', { q })).filter((i) => !cat || i.category === cat), list = all.slice(0, 80), m = mode();
  list.forEach((i) => { GOODS[i.id] = i; });
  const inCart = CART.lines.reduce((s, l) => { s[l.item.id] = 1; return s; }, {});
  return list.length ? `<div class="goods">${list.map((i) => `<button type="button" class="good ${inCart[i.id] ? 'in' : ''}" data-act="pos-add" data-id="${esc(i.id)}"><b>${esc(i.name)}</b><span class="p">${goodPrice(m.buy && i.cost !== undefined ? i.cost : i.price, i.cur)}</span><small class="${i.qty <= 0 ? 'red' : ''}">${qtyStr(i.qty)} ${esc(i.unit)}</small></button>`).join('')}</div>${all.length > 80 ? `<p class="muted small" style="padding:8px">يظهر 80 من ${all.length} مادة. اكتب جزءاً من الاسم لتصل إلى البقية.</p>` : ''}` : `<div class="empty">${q ? 'لا مادة بهذا الاسم أو الرمز' : 'لا مواد بعد. أضف موادك من «المستودعات».'}</div>`;
}
const drawGoods = async () => { const h = await goodsHtml($('#pos-q').value); if ($('#goods')) $('#goods').innerHTML = h; };
/** سعر المادة بعملة الفاتورة إن اختيرت، وإلا بعملتها */
const goodPrice = (v, cur) => { const x = CART.cur ? conv(v, cur, CART.cur) : null; return x === null ? money(v, cur) : raw(x, CART.cur); };
/** إجمالي السلة: بعملة الفاتورة، أو مبلغ لكل عملة */
const cartTotal = (r) => (r.bill ? one(r.bill.cur, r.bill.total) : r.total);
const goBar = () => `<span>${CART.lines.length ? `${CART.lines.length} في الفاتورة` : 'الفاتورة فارغة'}</span><span>${CALC_RES ? rawSums(cartTotal(CALC_RES)) : ''}</span>`;

const cf = (k, extra = '') => `class="f" data-input="cart-f" data-k="${k}" value="${esc(CART[k] || '')}" autocomplete="off" ${extra}`;
const csel = (k, list, label, empty) => `<select class="f" data-input="cart-f" data-k="${k}" aria-label="${esc(label)}">${options(list, CART[k], empty)}</select>`;
const ccur = (k, label, empty) => `<select class="f" data-cur data-input="cart-f" data-k="${k}" aria-label="${esc(label)}">${curOptions(CART[k], empty)}</select>`;
const cfield = (label, html, half = 'half') => `<label class="${half}"><span class="l">${label}</span>${html}</label>`;

function lineHtml(l, i) {
  const i1 = l.item, r = CALC_RES && CALC_RES.lines[i];
  const cur = CART.cur || i1.cur, b = r && (r.bill || r), price = l.price || (b ? plain(b.price) : '');
  return `<div class="cl"><div class="row"><b class="grow">${esc(i1.name)}</b><span data-lt="${i}">${b ? raw(b.total, cur) : ''}</span><button type="button" class="ib red" data-act="cart-del" data-i="${i}" aria-label="حذف ${esc(i1.name)}">${icon('trash')}</button></div>
    <div class="row cl-b"><button type="button" class="step" data-act="cart-step" data-i="${i}" data-n="1" aria-label="زيادة">+</button><input class="f num q" inputmode="decimal" data-input="line-f" data-i="${i}" data-k="qty" value="${esc(l.qty)}" aria-label="الكمية"><button type="button" class="step" data-act="cart-step" data-i="${i}" data-n="-1" aria-label="إنقاص">−</button>
      ${i1.pack_factor > 0 ? `<button type="button" class="btn small light" data-act="cart-pack" data-i="${i}" title="بدّل بين القطعة والعبوة">${esc(l.pack ? i1.pack_unit || 'عبوة' : i1.unit)} ⇄</button>` : `<small>${esc(i1.unit)}</small>`}
      <span class="muted">×</span><input class="f num p" inputmode="decimal" data-input="line-f" data-i="${i}" data-k="price" value="${esc(price)}" aria-label="السعر" ${canPrice() ? '' : 'readonly'}><small>${esc(symOf(cur))}</small>
      <button type="button" class="ib ${l.disc || l.note ? 'green' : ''}" data-act="cart-more" data-i="${i}" aria-label="خصم وملاحظة" title="خصم وملاحظة">${icon('note')}</button></div>
    ${l.more ? `<div class="row" style="margin-top:6px">${canDisc() ? `<input class="f d" data-input="line-f" data-i="${i}" data-k="disc" value="${esc(l.disc || '')}" placeholder="خصم أو %" aria-label="خصم السطر" style="width:96px">` : ''}<input class="f grow" data-input="line-f" data-i="${i}" data-k="note" value="${esc(l.note || '')}" placeholder="ملاحظة على السطر" aria-label="ملاحظة"></div>` : ''}</div>`;
}

function cartHtml() {
  const m = mode(), c = CART, p = c.party, fold = (k, title, html) => `<details data-fold="${k}" ${c.open[k] ? 'open' : ''}><summary>${title}</summary><div class="fg">${html}</div></details>`;
  const held = heldCarts().length;
  const adj = c.lines.length ? fold('adj', 'خصم وضريبة ونقل', `
      ${canDisc() ? cfield('خصم على الفاتورة', `<input ${cf('disc', 'placeholder="مبلغ أو 5%"')}>`) + cfield('عملة الخصم', ccur('disc_cur', 'عملة الخصم', 'حسب الفاتورة')) : ''}
      ${cfield('نقل وإضافات', `<input ${cf('ship', 'inputmode="decimal" placeholder="0"')}>`)}${cfield('عملتها', ccur('ship_cur', 'عملة النقل', 'حسب الفاتورة'))}
      ${cfield('ضريبة مضافة %', `<input ${cf('tax_pct', 'inputmode="decimal" placeholder="0"')}>`)}`) : '';
  const pay = c.lines.length && !m.quote ? fold('pay', c.debt ? 'الدفعة والتقسيط وربط الدين بالدولار' : 'عملة الدفع والباقي للزبون', c.debt ? `
      ${cfield('المدفوع الآن', `<input ${cf('paid', 'inputmode="decimal" placeholder="0"')}>`)}${cfield('بعملة', ccur('pay_cur', 'عملة الدفعة', 'حسب الفاتورة'))}
      ${cfield('الباقي ديناً', csel('credit_cur', LINK().concat({ id: '-', name: 'كل صنف بعملته كما في الفاتورة' }), 'ربط الدين بالدولار', 'حسب ربط حسابه'), 'full')}
      ${m.id === 'sale' || m.id === 'purchase' ? cfield('عدد الأقساط', `<input ${cf('inst_count', 'inputmode="numeric" placeholder="بلا تقسيط"')}>`) + cfield('كل', csel('inst_every', [{ id: '7', name: 'أسبوع' }, { id: '14', name: 'أسبوعين' }], 'المدة بين الأقساط', 'شهر')) + cfield('أول قسط', `<input type="date" ${cf('inst_first')}>`, 'full') : ''}` : `
      ${cfield('يدفع بعملة', ccur('pay_cur', 'عملة الدفع', c.cur ? 'بعملة الفاتورة' : 'كل مبلغ بعملته'), 'full')}
      ${m.id === 'sale' ? cfield('دفع الزبون', `<input ${cf('given', 'inputmode="decimal" placeholder="0"')}>`) + cfield('بعملة', ccur('given_cur', 'عملة ما دفعه', curName(givenCur()))) + '<div class="full" data-change-out></div>' : ''}`) : '';
  const other = c.lines.length ? fold('other', 'ملاحظة وتاريخ وتفاصيل', `
      ${cfield('ملاحظة تظهر على الفاتورة', `<input ${cf('note')}>`, 'full')}${m.quote ? cfield('صالح حتى', `<input type="date" ${cf('valid')}>`) : ''}${!p && m.quote ? cfield('باسم', `<input ${cf('name')}>`) : ''}
      ${boss() && !m.quote ? cfield('التاريخ', `<input type="date" ${cf('date')}>`) : ''}${boss() ? cfield(`كم ${esc(symOf(rateCur()))} للدولار هنا`, `<input ${cf('rate', `inputmode="decimal" placeholder="${perUsd(rateCur()) || ''}"`)}>`) : ''}
      ${!m.buy && can('price') ? cfield('شريحة السعر', csel('tier', TIERS, 'شريحة السعر', 'حسب الزبون')) : ''}${multiWh() ? cfield('المستودع', csel('wh', S.pos.whs, 'المستودع', (S.pos.whs.find((w) => w.id === (S.st.user.wh || 'main')) || {}).name || 'الرئيسي')) : ''}
      ${!m.quote ? cfield('الصندوق', csel('cash', S.pos.boxes, 'الصندوق', 'حسب العملة')) : ''}${!m.buy && S.pos.reps.length ? cfield('المندوب', csel('rep', S.pos.reps, 'المندوب', 'حسب الزبون')) : ''}`) : '';
  return `<div class="pos-lines"><div class="row" style="margin-bottom:8px"><button type="button" class="ib cart-back" data-act="pos-hide" aria-label="رجوع إلى المواد">${icon('back')}</button>
      <select class="f grow" data-input="cart-mode" aria-label="نوع المستند" ${c.replaces || c.quote || c.id ? 'disabled' : ''}>${options(MODES.filter((x) => !x.need || can(x.need)), c.mode)}</select>
      ${c.lines.length ? btn('cart-hold', 'تعليق', 'small light') + btn('cart-clear', 'تفريغ', 'small danger') : ''}${held ? btn('cart-held', `المعلّقة (${held})`, 'small light') : ''}</div>
    ${c.replaces || c.id ? `<div class="note">تعدّل ${esc(c.label)}. عند الحفظ يحل الجديد محل القديم.</div>` : c.quote ? `<div class="note">تحويل ${esc(c.label)} إلى فاتورة.</div>` : ''}
    <div class="row" style="margin-bottom:8px"><button type="button" class="f pickbtn grow" data-act="cart-party">${p ? `<b>${esc(p.name)}</b>` : m.buy ? 'اختر المورد' : 'زبون نقدي (اضغط لاختيار زبون)'}</button>${p ? `<button type="button" class="ib" data-act="cart-noparty" aria-label="بلا اسم">×</button>` : ''}
      <select class="f" style="width:152px;flex:none;margin-right:8px" data-cur data-change="cart-cur" aria-label="عملة الفاتورة" title="عملة الفاتورة">${curOptions(c.cur, 'كل صنف بعملته')}</select></div>
    <div data-bal></div>${c.lines.map(lineHtml).join('') || `<div class="empty">اضغط على مادة أو امسح باركودها لتدخل ${m.quote ? 'العرض' : 'الفاتورة'}</div>`}${adj}${pay}${other}</div>
    <div class="pos-foot"><div data-tot></div>${m.quote ? '' : `<div class="seg" style="display:flex;margin:6px 0" data-glide="debt" role="group" aria-label="طريقة الدفع (F4)">${[[0, m.id.indexOf('ret') === 0 ? 'نقداً' : 'نقدي'], [1, 'على الحساب']].map(([v, t]) => `<button type="button" style="flex:1;padding:10px" class="${!!c.debt === !!v ? 'on' : ''}" aria-pressed="${!!c.debt === !!v}" data-act="cart-debt" data-v="${v}">${t}</button>`).join('')}</div>`}
      <button type="button" class="btn big" style="margin:0" data-act="cart-save" ${c.lines.length ? '' : 'disabled'}>${c.replaces || c.id ? 'حفظ التعديل' : m.save}${isMobile() ? '' : '<span class="wide-only"> (F9)</span>'}<span class="go-total"></span></button></div>`;
}
/** عملة ما يدفعه الزبون إن لم تُختر، والعملة التي يُكتب سعرها لهذه الفاتورة */
const givenCur = () => CART.given_cur || CART.pay_cur || CART.cur || base();
const rateCur = () => (CART.cur && CART.cur !== 'USD' ? CART.cur : 'SYP');
const TIERS = [{ id: 1, name: 'مفرّق' }, { id: 2, name: 'نصف جملة' }, { id: 3, name: 'جملة' }];

async function calcCart() {
  if (!CART.lines.length && !CART.party) { CALC_RES = null; return; }
  const n = calcCart.n = (calcCart.n || 0) + 1;
  try { const r = await call('sale_calc', cartArgs()); if (n === calcCart.n) CALC_RES = r; }
  catch (e) { if (n === calcCart.n) CALC_RES = { error: e.message, lines: [], total: {}, all: {} }; }
}

/** يحدّث الأرقام في مكانها دون إعادة رسم الحقول (فلا يضيع مكان الكتابة) */
function drawTotals() {
  const r = CALC_RES, el = $('#cart [data-tot]');
  if ($('.pos-go')) $('.pos-go').innerHTML = goBar();
  if (!el) return;
  const row = (a, b, cls = '') => `<div class="tot ${cls}"><span>${a}</span><span>${b}</span></div>`;
  const m = mode();
  if (!r) el.innerHTML = '';
  else if (r.error) el.innerHTML = `<div class="red small">${esc(r.error)}</div>`;
  else {
    const b = r.bill, part = (k) => (b ? one(b.cur, b[k]) : r[k]), t = cartTotal(r), cs = codes(t), single = cs.length === 1;
    const extra = ['disc', 'tax', 'ship'].filter((k) => !none(part(k))), same = codes(r.all).filter((c) => !single || c !== cs[0]).slice(0, 4);
    el.innerHTML = `${extra.length ? row('المجموع', rawSums(part('sub'))) : ''}${extra.map((k) => row({ disc: 'الخصم', tax: 'الضريبة', ship: 'نقل وإضافات' }[k], (k === 'disc' ? '− ' : '') + rawSums(part(k)))).join('')}
      <div class="tot big"><span>الإجمالي</span><span ${single ? `data-roll="cart" data-v="${t[cs[0]]}" data-c="${cs[0]}"` : ''}>${rawSums(t)}</span></div>${cs.length && same.length ? row(`<small>${single ? 'يعادل' : 'أو كله'}</small>`, `<small>${same.map((c) => raw(r.all[c], c)).join(' أو ')}</small>`) : ''}
      ${CART.debt && !m.quote ? row(`يُسجَّل على الحساب${none(r.credit) ? '' : codes(r.credit).every((x) => x === 'USD') ? ' <small>(يتغير مع الدولار)</small>' : r.credit.USD ? '' : ' <small>(ثابت)</small>'}`, rawSums(r.credit)) : ''}${r.limit ? `<div class="red small">${esc(r.limit)}</div>` : ''}`;
    roll(el);
    const go = $('.go-total'); // الشاشة الضيقة: الإجمالي على زر الحفظ الظاهر دائماً
    if (go) go.innerHTML = '، ' + rawSums(t);
    r.lines.forEach((l, i) => {
      const t = $(`#cart [data-lt="${i}"]`), p = $(`#cart [data-i="${i}"][data-k=price]`);
      const v = l.bill || l;
      if (t) t.innerHTML = raw(v.total, r.bill ? r.bill.cur : l.cur);
      if (p && !CART.lines[i].price && document.activeElement !== p) p.value = plain(v.price);
    });
  }
  const bal = $('#cart [data-bal]');
  if (bal) bal.innerHTML = r && r.balance && !noDebt() ? `<p class="small muted" style="margin-bottom:8px">حسابه الآن: ${balText(r.balance)}</p>` : '';
  const ch = $('#cart [data-change-out]');
  if (ch) {
    const g = Math.round(num(CART.given) * 100), gc = givenCur(), tot = r && r.all[gc], left = g - tot;
    const also = curs().filter((c) => c.code !== gc && left > 0).slice(0, 3).map((c) => [conv(left, gc, c.code), c.code]).filter((x) => x[0]);
    ch.innerHTML = !g || !r || r.error ? '' : !tot ? '<span class="red">اكتب سعر هذه العملة لحساب الباقي</span>' : left < 0 ? `<span class="red">ينقص ${raw(-left, gc)}</span>` : `الباقي للزبون: <b>${raw(left, gc)}</b>${also.map((x) => ` أو <b>${raw(x[0], x[1])}</b>`).join('')}`;
  }
}
async function drawCart() {
  keepCart();
  await calcCart();
  const el = $('#cart');
  if (!el || S.page !== 'sell') return;
  const box = el.querySelector('.pos-lines'), at = box ? box.scrollTop : 0;
  el.innerHTML = cartHtml();
  el.querySelector('.pos-lines').scrollTop = at;
  glide(el);
  drawTotals();
}
let calcTimer;
function recalc() {
  keepCart();
  clearTimeout(calcTimer);
  calcTimer = setTimeout(async () => { await calcCart(); drawTotals(); }, 150);
}
const pageAfter = PAGES.sell.after;
PAGES.sell.after = () => { drawTotals(); pageAfter(); };
document.addEventListener('toggle', (e) => { const k = e.target.dataset && e.target.dataset.fold; if (k && CART) CART.open[k] = e.target.open; }, true);

// ---------- السلة ----------
async function cartAdd(item, qty = '1', pack = false) {
  const l = CART.lines.find((x) => x.item.id === item.id && !!x.pack === !!pack && !x.price && !x.disc && !x.note);
  if (l) l.qty = qtyPlain(Math.round((num(l.qty) + num(qty)) * 1000)); else CART.lines.push({ item, qty: String(qty), pack: !!pack });
  await drawCart();
  const g = $(`.good[data-id="${item.id}"]`);
  if (g) g.classList.add('in');
  const box = $('#cart .pos-lines');
  const c = box ? box.querySelectorAll('.cl') : [], row = c[l ? CART.lines.indexOf(l) : c.length - 1], bar = $('.pos-go');
  if (row) { row.scrollIntoView({ block: 'nearest' }); row.classList.add(l ? 'bump' : 'new'); }
  if (bar) { bar.classList.remove('bump'); void bar.offsetWidth; bar.classList.add('bump'); }
}
actions['pos-add'] = (el, d) => cartAdd(GOODS[d.id]);
actions['pos-cat'] = (el, d) => { flt().cat = d.c; document.querySelectorAll('.pos-items .chip').forEach((c) => c.classList.toggle('on', c === el)); glide($('.pos-items')); return drawGoods(); };
actions['pos-search'] = () => later(drawGoods, 150);
actions['pos-show'] = () => document.body.classList.add('show-cart');
actions['pos-hide'] = () => document.body.classList.remove('show-cart');
actions['cart-del'] = (el, d) => { CART.lines.splice(+d.i, 1); drawGoods(); return drawCart(); };
actions['cart-step'] = (el, d) => { const l = CART.lines[+d.i], q = num(l.qty) + +d.n; if (q > 0) l.qty = qtyPlain(Math.round(q * 1000)); return drawCart(); };
actions['cart-pack'] = (el, d) => { const l = CART.lines[+d.i]; l.pack = !l.pack; l.price = ''; return drawCart(); };
actions['cart-more'] = (el, d) => { const l = CART.lines[+d.i]; l.more = !l.more; return drawCart(); };
actions['line-f'] = (el, d) => { CART.lines[+d.i][d.k] = el.value; recalc(); };
actions['cart-f'] = (el, d) => { CART[d.k] = el.value; recalc(); };
/** ما كُتب باليد يتحوّل إلى العملة الجديدة بسعر اليوم */
actions['cart-cur'] = async (el) => {
  const was = CART.cur, to = el.value;
  if (to && !perUsd(to)) { el.value = was; throw new Error('اكتب سعر هذه العملة أولاً'); }
  CART.lines.forEach((l) => ['price', 'disc'].forEach((k) => { if (l[k] && !/[%٪]/.test(l[k])) { const v = conv(Math.round(num(l[k]) * 100), was || l.item.cur, to || l.item.cur); l[k] = v ? plain(v) : ''; } }));
  CART.cur = to; CART.rate = '';
  await drawCart(); await drawGoods();
};
actions['cart-mode'] = (el) => {
  const was = mode().buy, tax = CART.tax_pct; CART.mode = el.value;
  if (!!was !== !!mode().buy) { CART.party = null; CART.lines.forEach((l) => { l.price = ''; }); }
  if (!tax || tax === S.st.tax_pct) CART.tax_pct = newCart(CART.mode).tax_pct;
  run(async () => { await drawCart(); await drawGoods(); });
};
actions['cart-debt'] = async (el, d) => {
  if (+d.v && !CART.party && !await chooseParty()) return;
  CART.debt = !!+d.v;
  return drawCart();
};
async function chooseParty() {
  const c = await pickParty({ kind: mode().buy ? 'vendor' : 'customer', none: mode().buy ? '' : 'زبون نقدي' });
  if (c === undefined) return false;
  CART.party = c && { id: c.id, name: c.name };
  if (!c) CART.debt = false;
  await drawCart();
  return !!c;
}
actions['cart-party'] = chooseParty;
actions['cart-noparty'] = () => { CART.party = null; CART.debt = false; return drawCart(); };
actions['cart-clear'] = async () => { if (await ask('تفريغ الفاتورة من كل المواد؟', 'تفريغ')) { CART = newCart(CART.mode); document.body.classList.remove('show-cart'); await drawCart(); await drawGoods(); } };
actions['cart-hold'] = async () => {
  if (!CART.lines.length) throw new Error('الفاتورة فارغة');
  store.set('held', heldCarts().concat({ at: Date.now(), cart: CART, total: CALC_RES && cartTotal(CALC_RES) }));
  CART = newCart(CART.mode);
  document.body.classList.remove('show-cart');
  await drawCart(); await drawGoods();
  toast('عُلّقت الفاتورة. تجدها في «المعلّقة»');
};
actions['cart-held'] = () => sheet('الفواتير المعلّقة', `<div class="list">${heldCarts().map((h, i) => `<div class="it"><span class="grow"><span class="name">${esc((MODES.find((m) => m.id === h.cart.mode) || {}).name)}${h.cart.party ? ' · ' + esc(h.cart.party.name) : ''}</span><small>${when(h.at)} · ${h.cart.lines.map((l) => esc(l.item.name)).slice(0, 4).join('، ')}</small></span><span class="end">${h.total && !Array.isArray(h.total) ? rawSums(h.total) : ''}</span>${btn('held-open', 'متابعة', 'small', { i })}${btn('held-del', 'حذف', 'small danger', { i })}</div>`).join('') || '<div class="empty">لا فواتير معلّقة</div>'}</div>`);
actions['held-open'] = async (el, d) => {
  const list = heldCarts(), h = list.splice(+d.i, 1)[0];
  if (CART.lines.length) list.push({ at: Date.now(), cart: CART, total: CALC_RES && cartTotal(CALC_RES) });
  store.set('held', list);
  CART = h.cart; closeAll();
  await drawCart(); await drawGoods();
  document.body.classList.add('show-cart');
};
actions['held-del'] = async (el, d) => { if (!await ask('حذف هذه الفاتورة المعلّقة؟', 'حذف')) return; const list = heldCarts(); list.splice(+d.i, 1); store.set('held', list); closeAll(); await drawCart(); if (list.length) actions['cart-held'](); };

// ---------- الباركود ----------
async function posCode(code) {
  code = code.trim();
  if (!code) return;
  let r = await call('scan', { code });
  if (!r) { const list = await call('items', { q: code }); if (list.length === 1) r = { item: list[0], qty: '1' }; else if (list.length) return drawGoods(); }
  if (!r) throw new Error(`لا مادة بالرمز ${code}`);
  await cartAdd(r.item, r.qty, r.pack);
  $('#pos-q').value = '';
  await drawGoods();
}
actions['pos-scan'] = async () => { const c = await scan(BARCODES); if (c) await posCode(c); };

// ---------- الحفظ ----------
async function saveCart() {
  if (saving || !CART.lines.length) return; // ضغطتان متتاليتان أو F9 مع الزر: فاتورة واحدة
  saving = true;
  try {
    const m = mode(), a = cartArgs();
    let d;
    if (m.quote) d = await call('quote_save', Object.assign(a, { id: CART.id || '', order: m.id === 'order', name: CART.party ? '' : CART.name || '', valid: CART.valid || '' }));
    else if (m.id === 'sale') d = await forced('sale', a);
    else if (m.id === 'purchase') d = await call('doc_get', { doc: 'purchase', id: (await forced('purchase', a)).id });
    else d = await forced('free_return', Object.assign(a, { sale: m.id === 'ret' }));
    CART = newCart(CART.mode); CALC_RES = null;
    keepCart();
    document.body.classList.remove('show-cart');
    await loadStatus(); await render();
    toast('حُفظت ✓');
    docSheet(d, true);
    loadAlerts();
  } finally { saving = false; }
}
actions['cart-save'] = saveCart;

/** فاتورة جديدة من أي مكان. o: ما يُملأ مسبقاً */
async function openCart(o) {
  if (CART && CART.lines.length) store.set('held', heldCarts().concat({ at: Date.now(), cart: CART, total: null })); // ما كان مفتوحاً لا يضيع
  CART = Object.assign(newCart(o.mode), o);
  keepCart();
  document.body.classList.toggle('show-cart', CART.lines.length > 0);
  await go('sell');
}
actions['sell-new'] = async (el, d) => {
  if (CART === null) CART = store.get('cart', null);
  if (CART && CART.lines.length && CART.mode === d.mode && !d.party) return go('sell');
  return openCart({ mode: d.mode, party: d.party ? { id: d.party, name: d.name } : null });
};

/** يفتح مستنداً محفوظاً في السلة: تعديل (edit)، أو تحويل عرض إلى فاتورة، أو نسخة جديدة (copy) */
async function docToCart(d, how) {
  const t = d.terms || {}, b = t.bill, sub = docSums(d).sub, quote = d.doc === 'quote', buy = d.doc === 'purchase' || (quote && d.is_order);
  const lines = await Promise.all(d.lines.map(async (l) => { const v = l.bill || l; return { item: await call('item_get', { id: l.item }), qty: qtyPlain(l.packs || l.qty), pack: !!l.packs, price: plain(v.price), disc: v.disc ? plain(v.disc) : '', note: l.note || '' }; }));
  const c = { lines, cur: b ? b.cur : '', party: d.customer || d.vendor ? { id: d.customer || d.vendor, name: docParty(d) } : null, note: t.note || d.note || '', rep: t.rep || '', open: {}, label: `${docTitle(d)} رقم ${d.no}` };
  const dc = b ? one(b.cur, b.disc) : t.disc || {}, sh = b ? one(b.cur, b.ship) : t.ship || {}, dcs = codes(dc), shs = codes(sh);
  if (dcs.length > 1) c.disc = `${Math.round(dc[dcs[0]] / sub[dcs[0]] * 10000) / 100}%`; // خصم على عدة عملات كُتب نسبة
  else if (dcs.length) { c.disc = plain(dc[dcs[0]]); c.disc_cur = b ? '' : dcs[0]; }
  if (shs.length) { c.ship = plain(sh[shs[0]]); c.ship_cur = b ? '' : shs[0]; }
  c.tax_pct = t.tax_pct ? plain(t.tax_pct) : '';
  if (dcs.length || shs.length || t.tax_pct) c.open.adj = true;
  if (how === 'copy') c.mode = buy ? 'purchase' : 'sale';
  else if (quote && how === 'edit') Object.assign(c, { mode: d.is_order ? 'order' : 'quote', id: d.id, name: d.name || '', valid: d.valid ? isoOf(d.valid) : '' });
  else if (quote) Object.assign(c, { mode: buy ? 'purchase' : 'sale', quote: d.id });
  else {
    const pays = t.pay || [], now = pays.filter((p) => !p.credit), acc = pays.find((p) => p.credit), debt = docCredit(d);
    Object.assign(c, { mode: d.doc, replaces: d.id, debt, wh: d.wh && d.wh !== 'main' ? d.wh : '', cash: d.cash || '' });
    if (now.length && now.every((p) => p.cur === now[0].cur)) { c.pay_cur = now[0].cur; if (debt) { c.paid = plain(sum(now, 'amount')); c.open.pay = true; } }
    if (debt) c.credit_cur = acc ? acc.cur : '-';
  }
  if (how !== 'copy' || quote) c.rate = b && b.cur !== 'USD' ? perPlain(b.per) : t.rate ? plain(t.rate) : '';
  closeAll();
  await openCart(c);
}

KEYS.push((e) => {
  if (S.page !== 'sell' || layer() || !CART) return false;
  if (e.key === 'Enter' && e.target.id === 'pos-q') { clearTimeout(timer); run(() => posCode(e.target.value)); return true; }
  if (e.key === 'F2') { document.body.classList.remove('show-cart'); $('#pos-q').focus(); $('#pos-q').select(); return true; }
  if (e.key === 'F4' && !mode().quote) { run(() => actions['cart-debt'](null, { v: CART.debt ? 0 : 1 })); return true; }
  if (e.key === 'F8') { run(actions['cart-hold']); return true; }
  if (e.key === 'F9' || (e.ctrlKey && (e.key === 's' || e.key === 'S' || e.key === 'س'))) { run(saveCart); return true; }
  return false;
});
