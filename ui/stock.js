// المستودعات: المواد وبطاقاتها، الاستيراد والتصدير، الملصقات، الجرد والمناقلات، المستودعات، التصنيع.
'use strict';

PAGES.stock = {
  title: 'المواد والمستودعات', short: 'المواد', live: true,
  tabs: () => [['items', 'المواد']].concat(mgr() ? [['labels', 'ملصقات الباركود'], ['count', 'الجرد'], ['moves', 'المناقلات'], ['whs', 'المستودعات'], ['make', 'التصنيع']] : []),
  async html(tab) {
    if (tab === 'items') {
      const cats = await call('categories');
      return `<div class="bar">${search('الاسم أو الباركود أو الرمز')}${scanBtn('items-scan')}${cats.length ? fsel('cat', cats.map((c) => ({ id: c, name: c })), 'الفئة', 'كل الفئات') : ''}${fsel('st', [{ id: 'low', name: 'قاربت على النفاد' }, { id: 'zero', name: 'نفدت' }, ...(mgr() ? [{ id: 'old', name: 'المحذوفة' }] : [])], 'الحالة', 'كل المواد')}</div>
        ${mgr() ? `<div class="btns" style="margin-bottom:10px">${btn('item-form', icon('plus') + ' مادة جديدة')}${btn('price-change', 'تعديل أسعار بالجملة', 'light')}${btn('items-io', icon('file') + ' إكسل: استيراد وتصدير', 'light')}</div>` : ''}<div id="list"></div>`;
    }
    if (tab === 'labels') return labelsPage();
    if (tab === 'count') return countPage();
    if (tab === 'moves') {
      const list = multiWh() ? await call('transfers') : [];
      return `${multiWh() ? `<div class="bar">${btn('move-form', icon('plus') + ' مناقلة جديدة')}</div>` : '<div class="note">أضف مستودعاً ثانياً من «المستودعات» لتنقل بينها.</div>'}${listOf(list, (t) => it({ act: 'move', id: t.id }, `${esc(t.src)} ← ${esc(t.dst)}`, dots(t.no ? 'رقم ' + esc(t.no) : '', when(t.at), esc(t.by), esc(t.note)), `${t.lines.length} مواد`, t.voided ? 'void' : ''), 'لا مناقلات بعد')}`;
    }
    if (tab === 'whs') {
      const list = await call('warehouses');
      return `<div class="bar">${btn('wh-form', icon('plus') + ' مستودع')}</div>${listOf(list, (w) => it({ act: 'wh-form', id: w.id }, esc(w.name), dots(esc(w.branch), `${w.items || 0} مادة`), boss() ? `القيمة<br>${sumsHtml(w.costs)}` : ''))}`;
    }
    const [rec, prod] = await Promise.all([call('recipes'), call('productions')]);
    return `<div class="bar">${btn('recipe-form', icon('plus') + ' وصفة جديدة')}</div><p class="muted small" style="margin-bottom:8px">الوصفة: مادة تصنعها من مواد عندك، مثل سلة هدايا أو خلطة بهارات. التصنيع يُنقص المكوّنات ويزيد المنتج بتكلفتها.</p>
      ${listOf(rec, (r) => it({ act: 'recipe', id: r.id }, esc(r.name), `${qtyStr(r.qty)} ${esc(r.unit)} من ${r.parts.map((p) => `${esc(p.name)} ${qtyStr(p.qty)}`).join('، ')}`, `التكلفة<br>${money(r.cost, r.cur)}`), 'لا وصفات بعد')}
      <h3 class="sec">سجل التصنيع</h3>${listOf(prod, (p) => it({ act: 'production', id: p.id }, `${p.reverse ? 'تفكيك' : 'تصنيع'} ${qtyStr(p.qty)} ${esc(p.unit)} ${esc(p.name)}`, dots(p.no ? 'رقم ' + esc(p.no) : '', when(p.at), esc(p.by), esc(p.note)), money(p.cost, p.cur), p.voided ? 'void' : ''), 'لا عمليات تصنيع بعد')}`;
  },
  async list(tab) {
    if (tab !== 'items') return '';
    const f = flt(), low = (i) => i.qty <= i.min_qty;
    const rows = (await call('items', { q: f.q || '', all: f.st === 'old' })).filter((i) => (!f.cat || i.category === f.cat) && (f.st === 'old' ? i.archived : f.st === 'low' ? low(i) : f.st === 'zero' ? i.qty <= 0 : true));
    const value = total(rows, (i) => one(i.cur, i.cost && i.qty > 0 ? Math.round(i.cost * i.qty / 1000) : 0));
    return `${boss() ? boxesHtml([['عدد المواد', rows.length], ['قيمتها بالتكلفة', stack(value)]]) : ''}
      ${listOf(rows.slice(0, 300), (i) => it({ act: 'item', id: i.id }, esc(i.name), dots(esc(i.category), esc(i.barcode || i.code), i.shelf ? 'الرف ' + esc(i.shelf) : '', i.expiry ? `تنتهي ${dateStr(i.expiry)}` : '', i.archived ? '<span class="tag grey">محذوفة</span>' : ''), `${money(i.price, i.cur)}<br><span class="tag ${i.qty <= 0 ? 'red' : low(i) ? 'amber' : 'grey'}">${qtyStr(i.qty)} ${esc(i.unit)}</span>`), f.q ? 'لا مادة مطابقة' : 'لا مواد بعد')}${rows.length > 300 ? '<p class="muted small" style="padding:8px">تظهر أول 300 مادة. ابحث لتصل إلى البقية.</p>' : ''}`;
  },
  after(tab) { if (tab === 'count') countTotal(); },
};
actions['items-scan'] = async () => { const c = await scan(BARCODES); if (!c) return; const r = await call('scan', { code: c }); if (r) return openItem(r.item.id); throw new Error(`لا مادة بالباركود ${c}`); };

// ---------- بطاقة المادة ----------
actions['item-form'] = async (el, d) => itemForm(d.id ? await call('item_get', { id: d.id }) : {}, d.from);
async function itemForm(i, from) {
  const isNew = !i.id, cats = await call('categories'), p = (k) => (i[k] ? plain(i[k]) : ''), more = (id, label, t, value, x) => Object.assign({ id, label, t, value, half: true }, x);
  const l = form({
    title: isNew ? 'مادة جديدة' : 'تعديل ' + i.name, wide: true,
    fields: [
      { id: 'name', label: 'اسم المادة', value: i.name }, more('price', 'سعر البيع', 'amount', p('price')), more('cur', 'عملة السعر', 'cur', i.cur || (curOf(store.get('item_cur', '')) ? store.get('item_cur') : base()), { hint: 'بالدولار: يتبع السعر سعر الدولار كل يوم. بعملة أخرى: يبقى كما كتبتَه.' }),
      isNew ? more('qty', 'الكمية الموجودة', 'qty', '') : null, isNew ? more('cost', 'تكلفة الواحدة عليك', 'amount', '', { hint: 'ما دفعته ثمناً للواحدة، ومنها يُحسب ربحك.' }) : null, isNew ? await whField('في مستودع') : null,
      more('unit', 'الوحدة', '', i.unit || 'قطعة'), more('category', 'الفئة', '', i.category, { hint: cats.length ? cats.slice(0, 6).map((c) => `<button type="button" class="chip" style="padding:1px 9px;font-size:12px" data-act="set-field" data-f-id="category" data-v="${esc(c)}">${esc(c)}</button>`).join(' ') : '' }),
      { id: 'barcode', label: 'الباركود', value: i.barcode, after: btn('barcode-new', 'توليد', 'light', { to: 'barcode' }) + scanBtn('barcode-scan', { to: 'barcode' }) },
      more('min_qty', 'نبّهني عند كمية', 'qty', i.min_qty ? qtyPlain(i.min_qty) : ''), more('code', 'رمز داخلي', '', i.code, { hint: 'للميزان: خمسة أرقام.' }),
      { t: 'html', html: '<b>أسعار أخرى وعبوة</b>' }, more('price2', 'سعر نصف الجملة', 'amount', p('price2')), more('price3', 'سعر الجملة', 'amount', p('price3')),
      more('pack_unit', 'اسم العبوة', '', i.pack_unit, { ph: 'مثال: كرتونة' }), more('pack_factor', 'كم فيها؟', 'qty', i.pack_factor ? qtyPlain(i.pack_factor) : '', { ph: '12' }), more('pack_price', 'سعر العبوة', 'amount', p('pack_price'), { ph: 'السعر × العدد' }), more('pack_barcode', 'باركود العبوة', '', i.pack_barcode, { after: btn('barcode-new', 'توليد', 'light', { to: 'pack_barcode' }) }),
      { t: 'html', html: '<b>تفاصيل</b>' }, more('expiry', 'تاريخ الانتهاء', 'date', i.expiry), more('shelf', 'الرف', '', i.shelf), { id: 'specs', label: 'مواصفات', t: 'area', value: i.specs },
    ],
    save: async (v, l) => {
      const r = await call('item_save', Object.assign({ id: i.id || '' }, v));
      store.set('item_cur', v.cur);
      if (from === 'pos') { closeSheet(l); await cartAdd(await call('item_get', { id: r.id })); return drawGoods(); }
      if (!isNew) closeSheet();
      await done('حُفظت المادة ✓', l);
    },
  });
  return l;
}
actions['set-field'] = (el, d) => { $('#f-' + d.fId).value = d.v; };
actions['barcode-new'] = async (el, d) => { $('#f-' + d.to).value = (await call('barcode_new')).code; };
actions['barcode-scan'] = async (el, d) => { const c = await scan(BARCODES); if (c) $('#f-' + d.to).value = c; };

actions.item = (el, d) => openItem(d.id);
async function openItem(id) {
  const l = sheet('المادة', '<div data-item></div>', { wide: true });
  l.wh = '';
  l.refresh = async () => {
    const [i, card] = [await call('item_get', { id }), boss() ? await call('item_card', { id, wh: l.wh }) : null];
    l.item = i;
    l.querySelector('h2 span').textContent = i.name;
    const kv = [['الباركود', esc(i.barcode)], ['الرمز', esc(i.code)], ['الفئة', esc(i.category)], ['الرف', esc(i.shelf)], ['نصف الجملة', i.price2 ? raw(i.price2, i.cur) : ''], ['الجملة', i.price3 ? raw(i.price3, i.cur) : ''], ['العبوة', i.pack_factor ? `${esc(i.pack_unit)} = ${qtyStr(i.pack_factor)} ${esc(i.unit)}، ${raw(i.pack_price || Math.round(i.price * i.pack_factor / 1000), i.cur)}` : ''], ['تنتهي', dateStr(i.expiry)], ['المواصفات', esc(i.specs)]].filter((x) => x[1]);
    const margin = boss() && i.cost && i.price ? Math.round((i.price - i.cost) / i.price * 100) : 0;
    l.querySelector('[data-item]').innerHTML = `${boxesHtml([['السعر', `<b>${money(i.price, i.cur)}</b>`], ['الكمية', `<b>${qtyStr(i.qty)} ${esc(i.unit)}</b>`], boss() ? ['متوسط التكلفة', `<b>${money(i.cost, i.cur)}</b>`] : null, margin ? ['هامش الربح', `<b>${margin}%</b>`] : null])}
      ${kv.length ? `<p class="small" style="margin-bottom:10px">${kv.map((x) => `<span class="muted">${x[0]}:</span> ${x[1]}`).join(' &nbsp; ')}</p>` : ''}
      ${(i.stock || []).length > 1 ? `<div class="chips">${i.stock.map((w) => `<span class="tag grey">${esc(w.name)}: ${qtyStr(w.qty)}</span>`).join('')}</div>` : ''}
      ${mgr() ? `<div class="btns" style="margin-bottom:10px">${i.archived ? '' : btn('item-form', icon('edit') + ' تعديل', '', { id }) + btn('stock-form', 'إضافة كمية', 'light', { id, k: 'add' }) + btn('stock-form', 'تصحيح الكمية', 'light', { id, k: 'set' }) + btn('label-add', 'ملصق باركود', 'light', { id }) + btn('item-print', icon('print') + ' بطاقة المادة', 'light') + (i.qty > 0 ? btn('stock-form', 'إتلاف كل الكمية', 'light', { id, k: 'off' }) : '') + btn('item-del', 'حذف', 'danger', { id })}</div>` : ''}
      ${card ? `<h3 class="sec">حركة المادة</h3>${multiWh() ? `<select class="f auto" data-change="item-wh" aria-label="المستودع" style="margin-bottom:8px">${options(i.stock.map((w) => ({ id: w.wh, name: w.name })), l.wh, 'كل المستودعات')}</select>` : ''}${tbl(cardTable(card))}` : ''}`;
  };
  await l.refresh();
}
const cardTable = (c) => ({ head: ['التاريخ', 'الحركة', 'دخل', 'خرج', 'الرصيد', 'التكلفة', 'الموظف'], rows: (c.open ? [{ cells: ['', 'رصيد سابق', '', '', qtyStr(c.open), '', ''] }] : []).concat(c.rows.map((r) => ({ cells: [dayStr(r.at), dots(JK[r.kind] || r.kind, esc(r.note)), r.qty > 0 ? qtyStr(r.qty) : '', r.qty < 0 ? qtyStr(-r.qty) : '', qtyStr(r.balance), r.cost != null ? raw(r.cost, c.item.cur) : '', esc(r.by)] }))).slice(-200).reverse(), foot: ['المجموع', '', qtyStr(c.in), qtyStr(c.out), qtyStr(c.balance), '', ''] });
actions['item-wh'] = (el) => { const l = el.closest('.sheet'); l.wh = el.value; return l.refresh(); };
actions['item-print'] = async (el) => { const i = el.closest('.sheet').item, c = await call('item_card', { id: i.id }); return tablePreview('بطاقة مادة: ' + i.name, dots(i.barcode, i.category), [cardTable(c)], []); };
actions['item-del'] = async (el, d) => { if (!await ask('حذف هذه المادة من القوائم؟ تبقى فواتيرها محفوظة.', 'حذف')) return; await call('item_archive', { id: d.id }); await done('حُذفت ✓'); };
actions['stock-form'] = async (el, d) => {
  const i = el.closest('.sheet').item, k = d.k;
  if (k === 'off') return form({ title: 'إتلاف ' + i.name, ok: 'سجّل الإتلاف', danger: true, top: `<p>تخرج كل الكمية (${qtyStr(i.qty)} ${esc(i.unit)}) من المخزون وتُسجَّل خسارة بتكلفتها.</p>`, fields: [{ id: 'note', label: 'السبب', ph: 'مثال: انتهت صلاحيتها' }], save: async (v, l) => { await call('write_off', { item: i.id, note: v.note }); await done('سُجّل ✓', l); } });
  form({
    title: (k === 'add' ? 'إضافة كمية إلى ' : 'تصحيح كمية ') + i.name, top: k === 'add' ? '<p class="muted small">للبضاعة الموجودة أصلاً. أما ما تشتريه الآن فسجّله بفاتورة شراء.</p>' : '',
    fields: [{ id: 'qty', label: k === 'add' ? 'كم تضيف؟' : 'الكمية الصحيحة الآن', t: 'qty', half: true, value: k === 'set' ? qtyPlain(i.qty) : '' }, k === 'add' ? { id: 'cost', label: 'تكلفة الواحدة', t: 'amount', half: true, value: i.cost ? plain(i.cost) : '' } : null, await whField(), k === 'add' ? { id: 'note', label: 'ملاحظة' } : null],
    save: async (v, l) => { await call(k === 'add' ? 'stock_add' : 'stock_set', Object.assign(v, { item: i.id })); await done('حُفظ ✓', l); },
  });
};
actions['price-change'] = async () => {
  const cats = await call('categories');
  form({ title: 'تعديل أسعار بالجملة', ok: 'عدّل الأسعار', top: '<p class="muted small">يغيّر كل أسعار البيع بنسبة واحدة. اكتب −10 للتخفيض.</p>', fields: [{ id: 'pct', label: 'النسبة %', t: 'amount', half: true, ph: '10' }, { id: 'category', label: 'الفئة', t: 'select', half: true, list: cats.map((c) => ({ id: c, name: c })), empty: 'كل المواد' }, { id: 'cost', label: 'عدّل التكلفة أيضاً', t: 'check' }], save: async (v, l) => { if (!num(v.pct)) throw new Error('اكتب النسبة'); if (!await ask(`تغيير أسعار ${v.category || 'كل المواد'} بنسبة ${v.pct}%؟`, 'غيّر', false)) return; await call('price_change', v); await done('تغيّرت الأسعار ✓', l); } });
};

// ---------- إكسل ----------
const COLS = [['name', 'الاسم'], ['barcode', 'الباركود'], ['code', 'الرمز'], ['category', 'الفئة'], ['unit', 'الوحدة'], ['cur', 'العملة'], ['price', 'السعر'], ['price2', 'نصف الجملة'], ['price3', 'الجملة'], ['cost', 'التكلفة'], ['qty', 'الكمية'], ['min_qty', 'الحد الأدنى'], ['pack_unit', 'العبوة'], ['pack_factor', 'عدد العبوة'], ['pack_barcode', 'باركود العبوة'], ['pack_price', 'سعر العبوة'], ['expiry', 'الانتهاء'], ['shelf', 'الرف'], ['specs', 'المواصفات']];
actions['items-io'] = () => sheet('استيراد وتصدير المواد', `${btn('items-export', 'تصدير كل المواد', 'big')}${btn('items-template', 'ملف فارغ لتعبئته في إكسل', 'big light')}${btn('items-import', 'استيراد من ملف CSV', 'big light')}
  <label class="check"><input type="checkbox" id="imp-upd"><span>حدّث المواد الموجودة<small>تُعرف بالباركود أو الرمز أو الاسم. بدونها تُتجاوز. الكميات الموجودة لا تتغيّر.</small></span></label><p class="muted small">من إكسل: «حفظ باسم» ← «CSV UTF-8». العملة برمزها: SYP أو USD أو TRY أو أي عملة أضفتها.</p>`);
actions['items-template'] = () => saveCsv('items-template', [{ head: COLS.map((c) => c[1]), rows: [['شاي 500غ', '', '', 'مواد غذائية', 'قطعة', 'SYP', '25000', '', '', '20000', '10', '2', 'كرتونة', '12', '', '', '', '', '']] }]);
actions['items-export'] = async () => saveCsv('items', [{ head: COLS.map((c) => c[1]), rows: (await call('items', { q: '' })).map((i) => COLS.map(([k]) => (/price|cost/.test(k) ? (i[k] ? plain(i[k]) : '') : /qty|factor/.test(k) ? (i[k] ? qtyPlain(i[k]) : '') : esc(i[k] || '')))) }]);
/** قراءة CSV: يقبل الفاصلة والفاصلة المنقوطة، والنص بين علامتي اقتباس */
function parseCsv(text) {
  text = text.replace(/^\ufeff/, '');
  const first = text.split('\n')[0], sep = (first.match(/;/g) || []).length > (first.match(/,/g) || []).length ? ';' : first.indexOf('\t') >= 0 ? '\t' : ',';
  const rows = [[]];
  let cell = '', q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) { if (c === '"') { if (text[i + 1] === '"') { cell += '"'; i++; } else q = false; } else cell += c; }
    else if (c === '"') q = true;
    else if (c === sep || c === '\n') { rows[rows.length - 1].push(cell.trim()); cell = ''; if (c === '\n') rows.push([]); }
    else if (c !== '\r') cell += c;
  }
  rows[rows.length - 1].push(cell.trim());
  return rows.filter((r) => r.some((x) => x));
}
/** رمز العملة أو إشارتها أو اسمها كما كُتب في الملف. الفارغ: العملة الأساسية */
const csvCur = (x) => { const q = String(x || '').trim(), c = curs().find((c) => c.code === q.toUpperCase() || c.symbol === q || c.name === q); return c ? c.code : /دولار/.test(q) ? 'USD' : /ليرة|^ل/.test(q) ? 'SYP' : q ? q.toUpperCase() : base(); };
actions['items-import'] = async () => {
  const update = $('#imp-upd').checked, data = await openFile();
  if (!data) return;
  const rows = parseCsv(new TextDecoder().decode(Uint8Array.from(atob(data), (c) => c.charCodeAt(0))));
  const keys = (rows.shift() || []).map((h) => (COLS.find((c) => c[1] === h.replace(/^'/, '') || c[0] === h.toLowerCase()) || [])[0]);
  if (keys.indexOf('name') < 0) throw new Error('لا يوجد عمود «الاسم» في السطر الأول. استعمل الملف الفارغ من البرنامج');
  const r = await call('items_import', { update, rows: rows.map((r) => keys.reduce((o, k, i) => { if (k) o[k] = k === 'cur' ? csvCur(r[i]) : (r[i] || '').replace(/^'/, ''); return o; }, {})) });
  await done(null, layer());
  sheet('نتيجة الاستيراد', `${boxesHtml([['أُضيفت', r.added], ['حُدّثت', r.updated], ['تُجووزت', r.skipped]])}${r.errors.length ? tbl({ title: 'سطور فيها خطأ', head: ['السطر', 'المادة', 'السبب'], rows: r.errors.map((e) => [e.row, esc(e.name), esc(e.error)]) }) : ''}`);
};

// ---------- الملصقات ----------
const LABELS = { list: [], fmt: store.get('label', '50x25') };
function labelsPage() {
  const L = LABELS.list;
  return `<div class="bar">${btn('label-pick', icon('plus') + ' مادة')}${btn('label-all', 'كل المواد التي لها كمية', 'light')}<select class="f auto" data-change="label-fmt" aria-label="قياس الملصق">${options([{ id: '50x25', name: 'رول 50×25 مم' }, { id: '40x30', name: 'رول 40×30 مم' }, { id: 'A4-24', name: 'ورقة A4، ثلاثة أعمدة' }], LABELS.fmt)}</select></div>
    ${L.length ? `<div class="list">${L.map((x, i) => `<div class="it"><span class="grow"><span class="name">${esc(x.item.name)}</span><small>${esc((x.pack && x.item.pack_barcode) || x.item.barcode || x.item.code || 'بلا باركود')}</small></span>${x.item.pack_factor ? btn('label-pack', x.pack ? esc(x.item.pack_unit) : esc(x.item.unit), 'small light', { i }) : ''}<input class="f num" style="width:74px;margin:0 8px" inputmode="numeric" data-input="label-n" data-i="${i}" value="${esc(x.copies)}" aria-label="عدد الملصقات"><button type="button" class="ib red" data-act="label-del" data-i="${i}" aria-label="حذف">${icon('trash')}</button></div>`).join('')}</div>
      <div class="btns" style="margin:12px 0">${btn('label-print', icon('print') + ' طباعة الملصقات')}${btn('label-clear', 'تفريغ', 'danger')}</div><h3 class="sec">معاينة</h3><div class="paper-wrap" data-lbl>${labelsHtml(L.slice(0, 9).map((x) => Object.assign({}, x, { copies: 1 })), LABELS.fmt)}</div>` : '<div class="empty">أضف المواد التي تريد طباعة ملصقاتها</div>'}`;
}
async function labelAdd(i) {
  if (!i.barcode && !i.code) {
    if (!await ask(`«${i.name}» بلا باركود. توليد باركود لها؟`, 'ولّد باركود', false)) return;
    i.barcode = (await call('barcode_new')).code;
    await call('item_save', { id: i.id, barcode: i.barcode });
  }
  LABELS.list.push({ item: i, copies: '1' });
}
actions['label-pick'] = async () => { const i = await pickItem(); if (i) { await labelAdd(i); await render(); } };
actions['label-add'] = async (el, d) => { await labelAdd(await call('item_get', { id: d.id })); await go('stock', 'labels'); };
actions['label-all'] = async () => { const list = (await call('items', { q: '' })).filter((i) => i.qty > 0 && (i.barcode || i.code)); LABELS.list = list.map((item) => ({ item, copies: String(Math.max(1, Math.min(500, Math.floor(item.qty / 1000)))) })); await render(); };
actions['label-fmt'] = (el) => { LABELS.fmt = el.value; store.set('label', el.value); return render(); };
actions['label-n'] = (el, d) => { LABELS.list[+d.i].copies = el.value; };
actions['label-pack'] = (el, d) => { const x = LABELS.list[+d.i]; x.pack = !x.pack; return render(); };
actions['label-del'] = (el, d) => { LABELS.list.splice(+d.i, 1); return render(); };
actions['label-clear'] = () => { LABELS.list = []; return render(); };
actions['label-print'] = () => printPaper(labelsHtml(LABELS.list, LABELS.fmt), LABELS.fmt, 'labels');

// ---------- الجرد ----------
const COUNT = { wh: '', v: {}, items: [] };
async function countPage() {
  const wh = COUNT.wh = COUNT.wh || S.st.user.wh || 'main', list = await call('items', { q: '' });
  COUNT.items = list.map((i) => ({ id: i.id, name: i.name, unit: i.unit, cur: i.cur, cost: i.cost, shelf: i.shelf, have: (i.stock || []).length ? (i.stock.find((s) => s.wh === wh) || { qty: 0 }).qty : i.qty }));
  const q = (flt().q || '').trim(), show = COUNT.items.filter((i) => !q || i.name.indexOf(q) >= 0);
  return `<p class="muted small" style="margin-bottom:8px">اكتب ما عددته بجانب كل مادة. ما تتركه فارغاً لا يتغيّر.</p><div class="bar"><input class="f" type="search" data-input="count-q" value="${esc(q)}" placeholder="ابحث عن مادة" aria-label="بحث" id="count-q">${multiWh() ? `<select class="f auto" data-change="count-wh" aria-label="المستودع">${options(await call('warehouses'), wh)}</select>` : ''}</div>
    <div class="list">${show.slice(0, 400).map((i) => `<div class="it"><span class="grow"><span class="name">${esc(i.name)}</span><small>${i.shelf ? 'الرف ' + esc(i.shelf) + ' · ' : ''}في البرنامج ${qtyStr(i.have)} ${esc(i.unit)}</small></span><small data-cd="${esc(i.id)}" style="margin:0 8px">${countDiff(i)}</small><input class="f num" style="width:92px" inputmode="decimal" data-input="count-n" data-id="${esc(i.id)}" value="${esc(COUNT.v[i.id] || '')}" placeholder="المعدود" aria-label="المعدود من ${esc(i.name)}"></div>`).join('') || '<div class="empty">لا مواد</div>'}</div>
    <div class="card" style="margin-top:12px"><div data-count></div><div class="btns" style="margin-top:8px">${btn('count-save', 'احفظ الجرد')}</div></div>`;
}
const countDiff = (i) => { const v = COUNT.v[i.id]; if (!v) return ''; const d = Math.round(num(v) * 1000) - i.have; return d ? `<span class="${d < 0 ? 'red' : 'green'}">${d > 0 ? '+' : ''}${qtyStr(d)}</span>` : '<span class="green">مطابق</span>'; };
function countTotal() {
  const el = $('[data-count]');
  if (!el) return;
  let t = {}, n = 0;
  COUNT.items.forEach((i) => { const v = COUNT.v[i.id]; if (v) { n++; t = add(t, one(i.cur, Math.round((Math.round(num(v) * 1000) - i.have) * (i.cost || 0) / 1000))); } });
  el.innerHTML = n ? `عددتَ ${n} مادة. فرق القيمة بالتكلفة: <b>${signed(t)}</b>` : 'لم تعدّ شيئاً بعد.';
}
actions['count-n'] = (el, d) => { COUNT.v[d.id] = el.value.trim(); const i = COUNT.items.find((x) => x.id === d.id); $(`[data-cd="${d.id}"]`).innerHTML = countDiff(i); countTotal(); };
actions['count-q'] = (el) => { flt().q = el.value; later(async () => { await render(); const q = $('#count-q'); q.focus(); q.setSelectionRange(q.value.length, q.value.length); }); };
actions['count-wh'] = (el) => { COUNT.wh = el.value; COUNT.v = {}; return render(); };
actions['count-save'] = async () => {
  const lines = Object.keys(COUNT.v).filter((k) => COUNT.v[k]).map((item) => ({ item, qty: COUNT.v[item] }));
  if (!lines.length) throw new Error('اكتب الكمية المعدودة لمادة واحدة على الأقل');
  if (!await ask(`حفظ جرد ${lines.length} مادة؟ تصبح كمياتها كما كتبتها.`, 'احفظ', false)) return;
  await call('stocktake', { wh: COUNT.wh, lines, note: '' });
  COUNT.v = {};
  await done('حُفظ الجرد ✓', null);
};

// ---------- مواد متعددة في نموذج (مناقلة، وصفة) ----------
function linesBox(lines) {
  return `<div data-lines>${lines.map(lineRow).join('')}</div>${btn('ln-add', icon('plus') + ' مادة', 'light')}`;
}
const lineRow = (x) => `<div class="row" style="margin-bottom:6px" data-ln="${esc(x.item)}"><span class="grow">${esc(x.name)}</span><input class="f num" style="width:92px" inputmode="decimal" value="${esc(x.qty || '')}" placeholder="الكمية" aria-label="كمية ${esc(x.name)}"><small>${esc(x.unit || '')}</small><button type="button" class="ib red" data-act="ln-del" aria-label="حذف">${icon('trash')}</button></div>`;
const itemNames = async () => byId(await call('items', { q: '', all: true })); // المناقلات والتصنيع تحفظ معرّفات المواد
const readLines = (l) => Array.from(l.querySelectorAll('[data-ln]')).map((e) => ({ item: e.dataset.ln, qty: e.querySelector('input').value.trim() })).filter((x) => x.qty);
actions['ln-add'] = async (el) => { const l = el.closest('.sheet'), i = await pickItem(); if (!i) return; if (l.querySelector(`[data-ln="${i.id}"]`)) throw new Error('المادة موجودة في القائمة'); const box = l.querySelector('[data-lines]'); box.insertAdjacentHTML('beforeend', lineRow({ item: i.id, name: i.name, unit: i.unit })); box.lastElementChild.querySelector('input').focus(); };
actions['ln-del'] = (el) => el.closest('[data-ln]').remove();

actions['move-form'] = async () => {
  const w = await call('warehouses');
  form({ title: 'مناقلة بين المستودعات', ok: 'انقل', wide: true, fields: [{ id: 'from', label: 'من', t: 'select', list: w, value: w[0].id, half: true }, { id: 'to', label: 'إلى', t: 'select', list: w, value: w[1].id, half: true }, { t: 'html', html: linesBox([]) }, { id: 'note', label: 'ملاحظة' }], save: async (v, l) => { const lines = readLines(l); if (!lines.length) throw new Error('أضف مادة واحدة على الأقل بكميتها'); await forced('stock_move', Object.assign(v, { lines })); await done('نُقلت ✓', l); } });
};
actions.move = async (el, d) => { const t = (await call('transfers')).find((x) => x.id === d.id), n = await itemNames(); sheet(`مناقلة ${t.no || ''}`, `<p class="muted">${esc(t.src)} ← ${esc(t.dst)} · ${when(t.at)} · ${esc(t.by)}</p>${tbl({ head: ['المادة', 'الكمية'], rows: t.lines.map((l) => [esc((n[l.item] || {}).name), qtyStr(l.qty)]) })}${t.voided ? '<span class="tag red">ملغاة</span>' : btn('void', 'إلغاء المناقلة', 'danger', { id: t.id, what: 'هذه المناقلة' })}`); };
actions['wh-form'] = async (el, d) => {
  const w = d.id ? (await call('warehouses')).find((x) => x.id === d.id) : {};
  form({ title: w.id ? w.name : 'مستودع جديد', fields: [{ id: 'name', label: 'الاسم', value: w.name }, { id: 'branch', label: 'الفرع أو المكان', value: w.branch }], buttons: w.id && w.id !== 'main' ? btn('wh-del', 'حذف', 'danger', { id: w.id }) : '', save: async (v, l) => { await call('warehouse_save', Object.assign({ id: w.id || '' }, v)); await done('حُفظ ✓', l); } });
};
actions['wh-del'] = async (el, d) => { if (!await ask('حذف هذا المستودع؟')) return; await call('warehouse_delete', { id: d.id }); await done('حُذف ✓'); };

// ---------- التصنيع ----------
actions['recipe-form'] = async (el, d) => {
  const r = d.id ? (await call('recipes')).find((x) => x.id === d.id) : null;
  form({
    title: r ? 'تعديل الوصفة' : 'وصفة جديدة', wide: true, fields: [{ id: 'item', label: 'المنتج (مادة موجودة)', t: 'item', value: r && r.item, text: r && r.name }, { id: 'qty', label: 'كمية المنتج من هذه المكوّنات', t: 'qty', value: r ? qtyPlain(r.qty) : '1' }, { t: 'html', html: `<div class="l">المكوّنات</div>${linesBox(r ? r.parts.map((p) => ({ item: p.item, name: p.name, unit: p.unit, qty: qtyPlain(p.qty) })) : [])}` }, { id: 'note', label: 'ملاحظة', value: r && r.note }],
    save: async (v, l) => { if (!v.item) throw new Error('اختر المنتج'); const lines = readLines(l); if (!lines.length) throw new Error('أضف مكوّناً واحداً على الأقل بكميته'); await call('recipe_save', Object.assign(v, { id: r ? r.id : '', lines })); if (r) closeSheet(); await done('حُفظت الوصفة ✓', l); },
  });
};
actions.recipe = async (el, d) => {
  const r = (await call('recipes')).find((x) => x.id === d.id), can = Math.min(...r.parts.map((p) => Math.floor(p.have * r.qty / p.qty / 1000)));
  sheet(r.name, `${boxesHtml([['التكلفة', `<b>${money(r.cost, r.cur)}</b>`], ['سعر البيع', `<b>${money(r.price, r.cur)}</b>`], ['تستطيع تصنيع', Math.max(0, can)]])}${tbl({ head: ['المكوّن', 'يلزم', 'الموجود'], rows: r.parts.map((p) => [esc(p.name), `${qtyStr(p.qty)} ${esc(p.unit)}`, qtyStr(p.have)]) })}<div class="btns">${btn('make-form', 'صنّع', '', { id: r.id })}${btn('make-form', 'فكّك منتجاً إلى مكوّناته', 'light', { id: r.id, rev: 1 })}${btn('recipe-form', 'تعديل', 'light', { id: r.id })}${btn('recipe-del', 'حذف', 'danger', { id: r.id })}</div>`);
};
actions['recipe-del'] = async (el, d) => { if (!await ask('حذف هذه الوصفة؟ يبقى سجل ما صُنع بها.')) return; await call('recipe_archive', { id: d.id }); await done('حُذفت ✓'); };
actions['make-form'] = async (el, d) => { const wh = await whField(); form({ title: d.rev ? 'تفكيك' : 'تصنيع', ok: d.rev ? 'فكّك' : 'صنّع', fields: [{ id: 'qty', label: 'كم وحدة من المنتج؟', t: 'qty', value: '1' }, wh, { id: 'note', label: 'ملاحظة' }], save: async (v, l) => { await call('assemble', Object.assign(v, { recipe: d.id, reverse: !!d.rev })); await done(d.rev ? 'فُكّك ✓' : 'صُنع ✓', l); } }); };
actions.production = async (el, d) => { const p = (await call('productions')).find((x) => x.id === d.id), n = await itemNames(); sheet(`${p.reverse ? 'تفكيك' : 'تصنيع'} ${p.no || ''}`, `<p class="muted">${esc(p.name)}: ${qtyStr(p.qty)} ${esc(p.unit)} · ${when(p.at)} · ${esc(p.by)}</p>${tbl({ head: ['المكوّن', 'الكمية'], rows: p.parts.map((x) => [esc((n[x.item] || {}).name), qtyStr(x.qty)]) })}<p>التكلفة: ${money(p.cost, p.cur)}</p>${p.voided ? '<span class="tag red">ملغى</span>' : btn('void', 'إلغاء العملية', 'danger', { id: p.id, what: 'هذه العملية' })}`); };
