// الصناديق والعملات والسندات والشيكات والورديات، ودليل الحسابات والأصول الثابتة.
'use strict';

const VK = ['payment', 'vendor_payment', 'expense', 'income', 'transfer', 'exchange', 'journal', 'salary', 'advance'];

PAGES.money = {
  title: 'الصناديق والعملات', short: 'الصندوق', live: true, show: () => !stockOnly(),
  tabs: () => [boss() ? ['boxes', 'الصناديق'] : null, mgr() ? ['cur', 'العملات'] : null, ['vouchers', 'السندات'], mgr() ? ['checks', 'الشيكات'] : null, ['shifts', 'الورديات']].filter(Boolean),
  async html(tab) {
    if (tab === 'boxes') {
      const boxes = await call('boxes'), of = (bank) => total(boxes, (b) => (b.bank === bank ? boxView(b) : {}));
      const acts = [['transfer', 'نقل بين الصناديق'], ['exchange', 'تصريف عملة'], ['income', 'إيراد آخر']];
      return `${hero('كل النقد والبنوك', total(boxes, (b) => b.total), mgr() ? btn('account-form', icon('plus') + ' صندوق جديد', 'small glass', { box: 1 }) : '', boxes)}
        ${none(of(true)) ? '' : boxesHtml([['نقداً', stack(of(false))], ['في البنوك', stack(of(true))]])}
        <div class="boxes">${boxes.map(boxCard).join('')}</div>
        ${mgr() ? `<div class="btns" style="margin-top:14px">${btn('pay-any', 'قبض من زبون', '', { kind: 'payment' })}${btn('pay-any', 'دفع لمورد', 'light', { kind: 'vendor_payment' })}${btn('money-form', 'مصروف', 'light', { kind: 'expense' })}${acts.map(([k, t]) => btn('money-form', t, 'light', { kind: k })).join('')}</div>` : ''}`;
    }
    if (tab === 'cur') return curPage();
    if (tab === 'vouchers') return `<div class="bar">${search('الرقم أو الاسم أو البيان')}${fsel('kind', VK.map((k) => ({ id: k, name: JK[k] })), 'النوع', 'كل الأنواع')}${fdate('from', 'من', firstOfMonth())}${fdate('to', 'إلى')}${btn('pay-any', 'قبض', '', { kind: 'payment' })}${can('expense') ? btn('money-form', 'مصروف', 'light', { kind: 'expense' }) : ''}${boss() ? btn('vouchers-csv', icon('file') + ' إكسل', 'light') : ''}</div><div id="list"></div>`;
    if (tab === 'checks') return `<div class="bar">${fsel('st', [{ id: 'collected', name: 'محصّلة' }, { id: 'endorsed', name: 'مجيّرة' }, { id: 'bounced', name: 'مرتجعة' }, { id: 'all', name: 'الكل' }], 'الحالة', 'بانتظار الاستحقاق')}${btn('check-form', icon('plus') + ' شيك وارد', '', { incoming: 1 })}${btn('check-form', icon('plus') + ' شيك صادر', 'light', {})}</div><div id="list"></div>`;
    const list = await call('shifts'), mine = list.find((x) => !x.closed && x.by === S.st.user.name);
    return `<div class="bar">${mine ? btn('shift-close', 'أغلق ورديتي', '', { id: mine.id }) : btn('shift-open', 'افتح وردية')}</div>
      ${listOf(list, (x) => it({ act: 'shift', id: x.id }, `وردية ${esc(x.no)} · ${esc(x.by)}`, dots(when(x.opened), x.closed ? 'أُغلقت ' + when(x.closed) : '<span class="tag green">مفتوحة</span>', `${x.sales.count} فواتير`), x.closed ? (none(x.diff) ? '<span class="green">مطابقة</span>' : `الفرق<br>${signed(x.diff)}`) : sumsHtml(x.exp)), 'لا ورديات بعد')}`;
  },
  async list(tab) {
    const f = flt();
    if (tab === 'checks') return checksList(f);
    if (tab === 'cur') return worldList(f);
    const rows = (await voucherRows());
    return `${listOf(rows, (v) => it({ act: 'voucher', id: v.id }, `${JK[v.kind] || v.kind}${v.no ? ' ' + esc(v.no) : ''}${v.party_name ? ' · ' + esc(v.party_name) : v.account ? ' · ' + esc(v.account) : ''}`, dots(when(v.at), esc(v.memo), esc(v.by)), none(v.total) ? '' : signed(v.total), v.voided ? 'void' : ''), 'لا سندات في هذه الفترة')}`;
  },
};
const voucherRows = async () => { const f = flt(); return (await call('vouchers', { from: f.from === undefined ? firstOfMonth() : f.from || '2000-01-01', to: f.to || '', q: f.q || '' })).filter((v) => !f.kind || v.kind === f.kind); };
actions['vouchers-csv'] = async () => saveCsv('vouchers', [{ head: ['النوع', 'الرقم', 'التاريخ', 'الطرف', 'البند', 'الصندوق', 'البيان', 'الموظف', 'المبلغ', 'الحالة'], rows: (await voucherRows()).map((v) => [JK[v.kind] || v.kind, v.no || '', dayStr(v.at), esc(v.party_name || ''), esc(v.account || ''), esc(v.box || ''), esc(v.memo || ''), esc(v.by), MS(v.total), v.voided ? 'ملغى' : '']) }]);

// ---------- الصناديق ----------
const FIXED = [{ id: '', name: 'تتغير مع سعر الدولار' }, { id: '1', name: 'ثابتة بسعر يوم التسجيل' }];
/** كم يعادل ما في الصندوق: الليرة بالدولار، وغيرها بالعملة الأساسية */
function boxWorth(b) {
  const c = codes(b.total), to = viewCur() || (c.length === 1 && c[0] === base() ? 'USD' : base());
  if (!c.length) return '';
  const v = viewCur() || (c.length === 1 && c[0] === to) ? null : boxIn(b, to);
  return [v === null ? '' : 'تعادل ' + raw(v, to), b.fixed ? 'ثابتة بسعر التسجيل' : v === null ? '' : 'بسعر اليوم'].filter(Boolean).join('، ');
}
const boxCard = (b) => `<section class="box ${b.closed ? 'void' : ''}"><button type="button" class="box-h" data-act="box" data-id="${esc(b.id)}"><span class="grow"><b>${esc(b.name)}</b><small>${b.bank ? 'بنك' : 'صندوق'}${b.cur ? '، ' + esc(curName(b.cur)) + ' فقط' : ''}</small></span>${icon(b.bank ? 'books' : 'money')}</button>
  <div class="box-t">${stack(boxView(b))}<small>${boxWorth(b)}</small></div>${mgr() && !b.closed ? `<div class="row">${btn('box-money', icon('plus') + ' رصيد', 'small light', { kind: 'box_add', id: b.id })}${btn('box-money', 'سحب', 'small light', { kind: 'box_take', id: b.id })}</div>` : ''}</section>`;
actions.box = async (el, d) => {
  const b = (await call('boxes')).find((x) => x.id === d.id), at = { id: b.id };
  if (!mgr()) return actions.report(el, { name: 'ledger', account: b.id });
  const link = b.closed ? '' : `<p class="small muted" style="margin:0 0 6px">قيمة ما فيه بالعملات الأخرى</p><div class="seg" style="display:flex;margin-bottom:6px" data-glide="fixed" role="group" aria-label="قيمة ما فيه بالعملات الأخرى">${FIXED.map((x) => `<button type="button" style="flex:1;padding:10px" class="${!!x.id === b.fixed ? 'on' : ''}" aria-pressed="${!!x.id === b.fixed}" data-act="box-fix" data-id="${esc(b.id)}" data-v="${x.id}">${x.name}</button>`).join('')}</div><p class="small" style="margin:0 0 14px">${boxWorth(b)}</p>`;
  sheet(b.name, `${hero(b.bank ? 'رصيد البنك' : 'في الصندوق الآن', b.total, '', [b])}${link}<div class="btns">${b.closed ? '' : btn('box-money', 'إضافة رصيد', '', Object.assign({ kind: 'box_add' }, at)) + btn('box-money', 'سحب', 'light', Object.assign({ kind: 'box_take' }, at)) + btn('money-form', 'نقل إلى صندوق آخر', 'light', { kind: 'transfer', from: b.id, cur: b.cur }) + btn('money-form', 'تصريف عملة', 'light', { kind: 'exchange', from: b.id })}${btn('report', 'كشف الحركات', 'light', { name: 'ledger', account: b.id })}${btn('account-form', icon('edit') + ' تعديل', 'light', at)}${b.closed ? '' : btn('box-del', icon('trash') + ' حذف الصندوق', 'danger', at)}</div>`);
};
actions['box-fix'] = async (el, d) => {
  const b = (await call('boxes')).find((x) => x.id === d.id);
  await call('account_save', { id: b.id, name: b.name, kind: b.kind, parent: b.parent, is_box: true, bank: b.bank, cur: b.cur, fixed: !!d.v });
  await done(d.v ? 'قيمته ثابتة بسعر يوم التسجيل ✓' : 'قيمته تتغير مع سعر الدولار ✓', el.closest('.sheet'));
  await actions.box(null, { id: d.id });
};
/** إضافة رصيد أو سحب من رأس المال: لا يدخل في الأرباح */
actions['box-money'] = async (el, d) => {
  const list = (await call('boxes')).filter((b) => !b.closed), plus = d.kind === 'box_add', b = list.find((x) => x.id === d.id) || list[0];
  form({
    title: plus ? 'إضافة رصيد' : 'سحب رصيد', ok: plus ? 'أضف' : 'اسحب', top: `<p class="muted small">${plus ? 'نقد وضعتَه أنت في الصندوق. لا يُحسب ربحاً.' : 'نقد أخذتَه أنت من الصندوق. لا يُحسب مصروفاً.'}</p>`,
    fields: [{ id: 'amount', label: 'المبلغ', t: 'amount', half: true }, { id: 'cur', label: 'العملة', t: 'cur', value: b.cur || codes(b.total)[0], half: true }, { id: 'box', label: plus ? 'إلى صندوق' : 'من صندوق', t: 'select', list, value: b.id },
      plus ? { id: 'opening', label: 'كان فيه قبل البدء بالبرنامج', t: 'check', hint: 'يُسجَّل رصيداً افتتاحياً.' } : null, { id: 'note', label: 'ملاحظة' }],
    change: boxCur(list, 'box', 'cur'),
    save: async (v, l) => { await forced(d.kind, { box: v.box, cur: v.cur, amount: v.amount, note: v.note, source: v.opening ? 'opening' : '' }); if (layer() === l && l.previousElementSibling) closeSheet(l.previousElementSibling); await done(plus ? 'أُضيف الرصيد ✓' : 'سُجّل السحب ✓', l); },
  });
};
/** عند تغيير الصندوق تتبعه العملة إن كان لعملة واحدة */
const boxCur = (list, box, cur) => { let was = null; return (v, l) => { const b = list.find((x) => x.id === v[box]); if (b && b.id !== was && b.cur && was !== null) l.querySelector('#f-' + cur).value = b.cur; was = b ? b.id : ''; }; };
actions['box-del'] = async (el, d) => {
  const list = await call('boxes'), b = list.find((x) => x.id === d.id), end = async (l) => { closeAll(); await done('حُذف الصندوق ✓', l); };
  if (none(b.total)) { if (await ask(`حذف «${b.name}»؟ تبقى حركاته القديمة في التقارير.`, 'احذف')) { await call('box_close', { id: b.id }); await end(null); } return; }
  const to = list.filter((x) => x.id !== b.id && !x.closed && (!x.cur || codes(b.total).every((c) => c === x.cur)));
  form({
    title: 'حذف ' + b.name, ok: 'انقل واحذف', danger: true, top: `<p>فيه الآن <b>${rawSums(b.total)}</b>. أين يذهب هذا المبلغ؟</p>`,
    fields: [{ id: 'to', label: 'يُنقل إلى', t: 'select', list: to.concat({ id: '3101', name: 'أخذتُه أنا (سحب من رأس المال)' }) }],
    save: async (v) => { await call('box_close', { id: b.id, to: v.to }); await end(null); },
  });
};

// ---------- العملات ----------
const curAt = (r) => (r.at ? `آخر تحديث ${when(r.at)}` : 'لم تصل الأسعار من الإنترنت بعد');
async function curPage() {
  const r = S.world = await call('currencies');
  return `<div class="row" style="margin-bottom:10px"><p class="muted small grow">${curAt(r)}، وتتجدد وحدها كل 6 ساعات.</p>${btn('cur-live', icon('sync') + ' حدّث الآن', 'light')}</div>
    <div class="list">${curs().map((c) => it({ act: c.code === 'SYP' ? 'rate' : c.code === 'USD' ? '' : 'cur-form', code: c.code }, `${esc(c.name)} <span class="tag ${c.code === 'USD' ? 'amber' : c.auto ? 'green' : 'grey'}">${c.code === 'USD' ? 'كل العملات تُقاس به' : c.auto ? 'مربوطة بسعر السوق' : 'سعر ثابت كتبتَه'}</span>`, `<span dir="ltr">${esc(c.code)}</span>`, c.code === 'USD' ? '$1' : `<b class="m">${esc(perText(c))}</b>`)).join('')}</div>
    <div class="card" style="margin-top:14px"><div class="fg"><label class="half"><span class="l">عملتك الأساسية</span><select class="f" data-change="set-cur" data-k="base_cur">${options(CURS(), base())}</select><small class="hint">المجاميع الكبيرة تُعرض بها.</small></label>
      <label class="half"><span class="l">عملة الفواتير الجديدة</span><select class="f" data-change="set-cur" data-k="doc_cur">${options(CURS(), S.st.doc_cur, 'كل صنف بعملته')}</select><small class="hint">وتغيّرها في أي فاتورة.</small></label></div></div>
    <h3 class="sec">كل عملات العالم مقابل الدولار</h3><div class="bar">${search('اسم العملة أو البلد أو الرمز')}</div><div id="list"></div>`;
}
const fold = (x) => x.toLowerCase().replace(/[أإآ]/g, 'ا').replace(/ة/g, 'ه');
const worldList = (f) => { const rows = S.world.all.filter((x) => !curOf(x.code) && fold(`${x.name} ${x.code} ${x.symbol}`).indexOf(fold((f.q || '').trim())) >= 0); return rows.length ? `<div class="list">${rows.map((x) => `<div class="it">${curRow(x)}<span class="end num" style="margin-left:12px">${x.live ? `$1 = ${fmtNum(x.live / 1e6, x.live < 1e7 ? 4 : 2)}` : '—'}</span>${btn('cur-add', 'أضف', 'small light', { code: x.code })}</div>`).join('')}</div>` : '<div class="empty">لا عملة بهذا الاسم، أو هي في محلك أصلاً</div>'; };
actions['set-cur'] = async (el, d) => { S.st = await call('settings', { [d.k]: el.value, day_start: dayStart() }); toast('حُفظ ✓'); return render(); };
actions['cur-live'] = async () => { toast('جارٍ جلب الأسعار…'); await call('currencies_live'); await loadStatus(); await render(); toast('تحدّثت الأسعار ✓'); };
actions['cur-add'] = async (el, d) => { if (await enableCur(S.world.all.find((x) => x.code === d.code))) await render(); };
actions['cur-form'] = async (el, d) => { const r = await call('currencies'), c = r.mine.find((x) => x.code === d.code); curForm(Object.assign({}, r.all.find((x) => x.code === d.code) || {}, c)); };
/** ربط العملة بالدولار: بسعر السوق وحدها، أو بسعر ثابت. cb: يُستدعى برمزها، أو بفارغ إن أُغلقت */
function curForm(c, cb) {
  const mine = curOf(c.code), live = c.live ? fmtNum(c.live / 1e6, 4) : '';
  const l = form({
    title: c.name, ok: mine ? 'حفظ' : 'أضف العملة',
    top: live ? '' : '<div class="note">لم يصل سعر هذه العملة من الإنترنت. اكتب سعرها الآن، ويمكنك ربطها لاحقاً.</div>',
    fields: [
      live ? { id: 'auto', label: 'مربوطة بسعر الدولار في السوق', t: 'check', value: mine ? mine.auto : true, hint: `سعرها الآن ${live} للدولار، ويتجدد وحده. أطفئها لتكتب سعراً ثابتاً.` } : null,
      { id: 'per', label: `كم ${c.name} يساوي الدولار الواحد؟`, t: 'amount', value: perPlain((mine || {}).per || c.live) }, { id: 'name', label: 'الاسم كما يظهر عندك', value: c.name, half: true }, { id: 'symbol', label: 'الرمز على الفواتير', value: c.symbol, half: true },
    ],
    buttons: mine ? btn('cur-del', 'حذف العملة', 'danger', { code: c.code }) : '',
    change: (v, x) => { x.querySelector('#f-per').disabled = !!v.auto; },
    save: async (v, x) => { await call('currency_save', Object.assign({ code: c.code, name: v.name, symbol: v.symbol }, v.auto ? { auto: true } : { per: v.per })); if (cb) { x.onclose = null; closeSheet(x); await loadStatus(); return cb(c.code); } await done('حُفظ ✓', x); },
  });
  if (cb) l.onclose = () => cb('');
}
actions['cur-del'] = async (el, d) => { if (!await ask('حذف هذه العملة من محلك؟')) return; await call('currency_delete', { code: d.code }); await done('حُذفت ✓'); };

// ---------- السندات ----------
const MF = {
  payment: { t: 'قبض من زبون', ok: 'اقبض', party: 'customer', who: 'الزبون' }, vendor_payment: { t: 'دفع لمورد', ok: 'ادفع', party: 'vendor', who: 'المورد' },
  debt: { t: 'رصيد سابق على زبون', party: 'customer', who: 'الزبون', nobox: true }, vendor_debt: { t: 'رصيد سابق لمورد علينا', party: 'vendor', who: 'المورد', nobox: true },
  expense: { t: 'مصروف', acc: 'expense', who: 'نوع المصروف' }, income: { t: 'إيراد آخر', acc: 'income', who: 'نوع الإيراد' }, transfer: { t: 'نقل بين الصناديق' }, exchange: { t: 'تصريف عملة' },
};
/** v: قيم سند موجود عند تعديله (replaces) */
async function moneyForm(kind, v = {}) {
  const m = MF[kind], boxes = await call('boxes'), edit = !!v.replaces;
  const box = (id, label, val, half) => ({ id, label, t: 'select', list: boxes, value: val, empty: kind === 'transfer' ? undefined : 'حسب العملة', half });
  // حسابات يسجّلها البرنامج بنفسه (المبيعات، الرواتب، الإهلاك…) لا تُختار هنا
  const accs = m.acc ? (mgr() ? (await call('accounts')).filter((a) => a.kind === m.acc && a.id.length > 2 && ['4101', '4102', '4190', '4191', '5101', '5102', '5106', '5107'].indexOf(a.id) < 0) : EXPENSES) : [];
  const amount = [{ id: 'amount', label: 'المبلغ', t: 'amount', value: v.amount, half: true }, { id: 'cur', label: 'العملة', t: 'cur', value: v.cur || (boxes.find((b) => b.id === v.from) || {}).cur || base(), half: true }];
  const date = boss() ? { id: 'date', label: 'التاريخ', t: 'date', value: v.date || today() } : null, note = { id: 'note', label: 'البيان', value: v.note };
  let fields;
  if (kind === 'exchange') fields = [{ id: 'from_amount', label: 'أخرجتَ', t: 'amount', value: v.from_amount, half: true }, { id: 'from_cur', label: 'بعملة', t: 'cur', value: v.from_cur || (boxes.find((b) => b.id === v.from) || {}).cur || 'USD', half: true }, { id: 'to_amount', label: 'وأدخلتَ', t: 'amount', value: v.to_amount, half: true }, { id: 'to_cur', label: 'بعملة', t: 'cur', value: v.to_cur || base(), half: true }, box('from', 'من صندوق', v.from, true), box('to', 'إلى صندوق', v.to, true), note, date];
  else if (kind === 'transfer') fields = [box('from', 'من', v.from || (boxes[0] || {}).id, true), box('to', 'إلى', v.to || (boxes.find((b) => b.id !== (v.from || (boxes[0] || {}).id)) || {}).id, true)].concat(amount, note, date);
  else fields = [m.party ? (v.party && !edit ? null : { id: 'customer', label: m.who, t: 'party', kind: m.party, value: v.party, text: v.name }) : { id: 'account', label: m.who, t: 'select', list: accs, value: v.account }].concat(amount,
    m.party && !m.nobox ? [{ id: 'for_cur', label: 'يُسدَّد من دين', t: 'select', list: [{ id: '-', name: 'العملة نفسها' }].concat(CURS()), value: v.for_cur || (edit ? '-' : ''), empty: 'حسب دينه', half: true, hint: v.acc === 'USD' ? 'دينه مربوط بالدولار: يُحسم منه بسعر اليوم.' : 'مثلاً: دفع دولاراً عن دين بالليرة.' }, { id: 'for_amount', label: 'ما يُحسم من الدين', t: 'amount', value: v.for_amount, half: true, ph: 'بسعر اليوم' }] : [],
    m.nobox ? { id: 'credit_cur', label: 'هذا الدين', t: 'select', list: LINK().concat({ id: '-', name: 'بعملته كما كُتب' }), value: edit ? '-' : '', empty: v.acc === undefined ? 'حسب ربط حسابه' : 'حسب حسابه: ' + linkName(v.acc) } : null,
    m.nobox ? null : box('cash', kind === 'income' || kind === 'payment' ? 'إلى صندوق' : 'من صندوق', v.cash || S.st.user.cash), note, date,
    m.party && !m.nobox ? { id: 'back', label: kind === 'payment' ? 'هذا مبلغ أعدتُه للزبون' : 'هذا مبلغ أعاده المورد لي', t: 'check', value: v.back } : null);
  form({
    title: edit ? 'تعديل ' + m.t : m.t + (v.name && !edit ? ': ' + v.name : ''), ok: edit ? 'حفظ التعديل' : m.ok || 'حفظ', fields,
    change: (x, l) => {
      const f = l.querySelector('#f-for_amount');
      if (f) f.closest('.half').hidden = !x.for_cur || x.for_cur === '-' || x.for_cur === x.cur;
      if (m.nobox) { const to = x.credit_cur || v.acc, w = to && to !== '-' && to !== x.cur ? conv(Math.round(num(x.amount) * 100), x.cur, to) : null; out(l, w ? `يُسجَّل <b>${raw(w, to)}</b> بسعر اليوم` : ''); }
      if (kind === 'exchange') { const a = num(x.from_amount), b = num(x.to_amount), up = b >= a; out(l, a && b && x.from_cur !== x.to_cur ? `<span class="muted">سعر التصريف: ${raw(100, up ? x.from_cur : x.to_cur)} = ${raw(Math.round((up ? b / a : a / b) * 100), up ? x.to_cur : x.from_cur)}</span>` : ''); }
    },
    save: async (x, l) => {
      if (m.party && !x.customer) x.customer = v.party;
      if (m.party && !x.customer) throw new Error('اختر ' + m.who);
      if (x.for_cur === '-' || x.for_cur === x.cur) { x.for_cur = '-'; x.for_amount = ''; }
      if (edit) x.replaces = v.replaces;
      if (x.date === today() && !edit) x.date = '';
      const r = await forced(kind, x);
      if (edit) closeSheet();
      await done('حُفظ ✓', l);
      if (!m.nobox && r.id) await openVoucher(r.id);
    },
  });
}
const EXPENSES = [['5103', 'الإيجار'], ['5104', 'الكهرباء والأمبيرات'], ['5105', 'النقل والمواصلات'], ['5108', 'الاتصالات والإنترنت'], ['5109', 'الصيانة'], ['5199', 'مصاريف أخرى']].map(([id, name]) => ({ id, name }));
actions['money-form'] = (el, d) => moneyForm(d.kind, { party: d.party, name: d.name, from: d.from, cur: d.cur, acc: d.acc });
actions['pay-any'] = async (el, d) => {
  const c = await pickParty({ kind: MF[d.kind].party, title: d.kind === 'payment' ? 'ممّن تقبض؟' : 'لمن تدفع؟' });
  if (c) await moneyForm(d.kind, { party: c.id, name: c.name, acc: c.acc_cur });
};

actions.voucher = (el, d) => openVoucher(d.id);
async function openVoucher(id) {
  const v = await call('voucher_get', { id }), op = v.op, name = vTitle(v);
  const edit = mgr() && !v.voided && op && (MF[op.t] || op.t === 'journal') && !op.inst && !/^3/.test(op.account || '');
  const b = [edit ? btn('voucher-edit', icon('edit') + ' تعديل', 'light') : '', !v.voided && can('delete') ? btn('void', 'إلغاء السند', 'danger', { id: v.id, what: `${name} ${v.no || ''}` }) : '', v.party && !noDebt() ? btn('party', 'حساب ' + esc(v.party_name), 'light', { id: v.party }) : ''].join('');
  const l = preview({ title: `${name} ${v.no || ''}`, file: `voucher-${v.no || 'x'}`, html: (k) => voucherHtml(v, k), text: () => textOf(`${esc(v.shop.name)}\n${name} ${v.no || ''}\n${when(v.at)}\n${v.party_name ? esc(v.party_name) + '\n' : ''}المبلغ: ${rawSums(mapSums(v.total, Math.abs))}${v.memo ? '\n' + esc(v.memo) : ''}${v.balance ? '\nالرصيد: ' + balText(v.balance) : ''}`), phone: v.party ? v.phone : '', extra: `<div class="btns" style="margin-top:8px">${b}</div>` });
  l.v = v;
}
actions['voucher-edit'] = async (el) => {
  const v = el.closest('.sheet').v, o = v.op, m = (x) => (x ? plain(x) : '');
  if (o.t === 'journal') return journalForm({ replaces: v.id, memo: o.memo, date: isoOf(v.at), lines: o.lines.map((l) => ({ account: l.account, cur: l.cur, debit: l.amount > 0 ? m(l.amount) : '', credit: l.amount < 0 ? m(-l.amount) : '', party: l.party || '', name: (v.lines.find((x) => x.party === l.party) || {}).party_name })) });
  await moneyForm(o.t, { replaces: v.id, party: o.customer || o.vendor, name: v.party_name, account: o.account, cur: o.cur, amount: m(o.amount), note: o.note, cash: o.cash, for_cur: o.pays ? o.pays[0] : '', for_amount: o.pays ? m(o.pays[1]) : '', back: o.back, date: isoOf(v.at), from: o.from, to: o.to, from_cur: o.from_cur, to_cur: o.to_cur, from_amount: m(o.from_amount), to_amount: m(o.to_amount) });
};

// ---------- القيد اليدوي المركّب ----------
async function journalForm(v = {}) {
  const accs = await call('accounts');
  const rows = v.lines || [{ cur: base() }, { cur: base() }];
  const row = (r, i) => `<div class="cl" data-jrow="${i}"><div class="row"><select class="f grow" data-k="account" aria-label="الحساب">${options(accs.map((a) => ({ id: a.id, name: `${a.id.length < 8 ? a.id + ' ' : ''}${a.name}` })), r.account, 'اختر الحساب')}</select><button type="button" class="ib red" data-act="jrow-del" aria-label="حذف السطر">${icon('trash')}</button></div>
    <div class="row" style="margin-top:6px"><input class="f num grow" data-k="debit" inputmode="decimal" placeholder="مدين" aria-label="مدين" value="${esc(r.debit || '')}"><input class="f num grow" data-k="credit" inputmode="decimal" placeholder="دائن" aria-label="دائن" value="${esc(r.credit || '')}"><select class="f" style="width:128px" data-cur data-k="cur" aria-label="العملة">${curOptions(r.cur)}</select></div>
    <div style="margin-top:6px" data-party-box ${/^(1110|2101)$/.test(r.account || '') ? '' : 'hidden'}><button type="button" class="f pickbtn" data-act="field-pick" data-t="party" data-kind="" data-empty="" data-title="الطرف">${esc(r.name || 'اختر الطرف…')}</button><input type="hidden" data-k="party" value="${esc(r.party || '')}"></div></div>`;
  const read = (l) => Array.from(l.querySelectorAll('[data-jrow]')).map((e) => { const o = {}; e.querySelectorAll('[data-k]').forEach((x) => { o[x.dataset.k] = x.value.trim(); }); o.name = (e.querySelector('.pickbtn') || {}).textContent; return o; });
  const l = form({
    title: v.replaces ? 'تعديل القيد' : 'قيد يدوي', wide: true, ok: 'حفظ القيد', top: '<p class="muted small">مجموع المدين يساوي مجموع الدائن لكل عملة.</p>',
    fields: [{ id: 'memo', label: 'البيان', value: v.memo }, { id: 'date', label: 'التاريخ', t: 'date', value: v.date || today() }, { t: 'html', html: `<div data-jrows>${rows.map(row).join('')}</div>${btn('jrow-add', icon('plus') + ' سطر', 'light')}` }],
    save: async (x, l) => {
      const lines = read(l).filter((r) => r.account && (r.debit || r.credit));
      if (lines.length < 2) throw new Error('القيد يحتاج سطرين على الأقل');
      await call('journal_add', { memo: x.memo, date: x.date === today() && !v.replaces ? '' : x.date, lines, replaces: v.replaces || '' });
      if (v.replaces) closeSheet();
      await done('حُفظ القيد ✓', l);
    },
  });
  l.addRow = () => l.querySelector('[data-jrows]').insertAdjacentHTML('beforeend', row({ cur: base() }, Date.now()));
  const balance = () => { const d = total(read(l), (x) => (x.cur === '+' ? {} : one(x.cur, Math.round((num(x.debit) - num(x.credit)) * 100)))); out(l, none(d) ? '<span class="green">متوازن</span>' : `<span class="red">غير متوازن: الفرق ${rawSums(d)}</span>`); };
  l.addEventListener('input', balance);
  l.addEventListener('change', (e) => { if (e.target.dataset.k === 'account') e.target.closest('[data-jrow]').querySelector('[data-party-box]').hidden = !/^(1110|2101)$/.test(e.target.value); balance(); });
  l.total = balance;
  if (v.lines) balance();
}
actions['journal-form'] = () => journalForm();
actions['jrow-add'] = (el) => el.closest('.sheet').addRow();
actions['jrow-del'] = (el) => { const l = el.closest('.sheet'); el.closest('[data-jrow]').remove(); l.total(); };

// ---------- الشيكات ----------
const CS = { pending: ['بانتظار الاستحقاق', ''], collected: ['محصّل', 'green'], endorsed: ['مجيّر', 'amber'], bounced: ['مرتجع', 'red'] };
async function checksList(f) {
  const rows = await call('checks', { status: f.st === 'all' ? '' : f.st || 'pending' });
  const p = rows.filter((k) => k.status === 'pending'), t = (inc) => stack(total(p.filter((k) => k.incoming === inc), 'amount'));
  return `${boxesHtml([['شيكات لنا قيد الانتظار', t(true)], ['شيكات علينا قيد الانتظار', t(false)]])}
    ${rows.map((k) => `<div class="card"><div class="row"><b class="grow">${k.incoming ? 'وارد من' : 'صادر إلى'} ${esc(k.party_name || '')}</b><b>${money(k.amount, k.cur)}</b></div>
      <p class="small muted" style="margin:4px 0">${dots(k.no ? 'رقم ' + esc(k.no) : '', esc(k.bank), 'يستحق ' + dayStr(k.due) + (k.status === 'pending' && k.due < dayStart() ? ' <span class="tag red">فات موعده</span>' : ''), `<span class="tag ${(CS[k.status] || ['', ''])[1]}">${k.status === 'collected' && !k.incoming ? 'صُرف' : (CS[k.status] || [k.status])[0]}</span>`, k.to_name ? 'إلى ' + esc(k.to_name) : '', esc(k.note))}</p>
      <div class="btns">${k.status === 'pending' ? btn('check-act', k.incoming ? 'حُصّل' : 'صُرف من حسابنا', 'small', { id: k.id, do: 'collect' }) + (k.incoming ? btn('check-act', 'تجيير لمورد', 'small light', { id: k.id, do: 'endorse' }) : '') + btn('check-act', 'رجع بلا رصيد', 'small danger', { id: k.id, do: 'bounce' }) + btn('void', 'حذف', 'small danger', { id: k.op, what: 'هذا الشيك', keep: 1 }) : `${k.status === 'endorsed' ? btn('check-act', 'رجع بلا رصيد', 'small danger', { id: k.id, do: 'bounce' }) : ''}${k.act ? btn('void', 'تراجع عن آخر إجراء', 'small light', { id: k.act, what: 'آخر إجراء على الشيك', keep: 1 }) : ''}`}</div></div>`).join('') || '<div class="empty">لا شيكات هنا</div>'}`;
}
actions['check-form'] = (el, d) => form({
  title: d.incoming ? 'شيك وارد من زبون' : 'شيك صادر إلى مورد', top: `<p class="muted small">${d.incoming ? 'يُحسم من دين الزبون الآن، ويدخل الصندوق عند تحصيله.' : 'يُحسم مما علينا الآن، ويخرج من الصندوق عند صرفه.'}</p>`,
  fields: [{ id: 'party', label: d.incoming ? 'الزبون' : 'المورد', t: 'party', kind: d.incoming ? 'customer' : 'vendor' }, { id: 'amount', label: 'المبلغ', t: 'amount', half: true }, { id: 'cur', label: 'العملة', t: 'cur', half: true }, { id: 'no', label: 'رقم الشيك', half: true }, { id: 'bank', label: 'البنك', half: true }, { id: 'due', label: 'تاريخ الاستحقاق', t: 'date' }, { id: 'note', label: 'ملاحظة' }],
  save: async (v, l) => { await call('check_add', Object.assign(v, { incoming: !!d.incoming })); await done('سُجّل الشيك ✓', l); },
});
actions['check-act'] = async (el, d) => {
  const act = d.do;
  if (act === 'bounce') { if (!await ask('الشيك رجع بلا رصيد؟ يعود الدين على صاحبه كما كان.', 'نعم، رجع')) return; await call('check_act', { id: d.id, act }); return done('سُجّل ✓', null); }
  form({ title: act === 'collect' ? 'تحصيل الشيك' : 'تجيير الشيك', fields: [act === 'collect' ? await boxField('الصندوق أو البنك') : { id: 'party', label: 'المورد', t: 'party', kind: 'vendor' }], save: async (v, l) => { if (act === 'endorse' && !v.party) throw new Error('اختر المورد'); await forced('check_act', Object.assign(v, { id: d.id, act })); await done('سُجّل ✓', l); } });
};

// ---------- الورديات ----------
actions['shift-open'] = () => form({ title: 'فتح وردية', ok: 'افتح', top: '<p class="muted small">اكتب النقد الموجود في الدرج الآن.</p>', fields: [{ id: 'open', label: 'في الدرج الآن', t: 'sums', value: CURS().slice(0, 2).map((c) => c.id) }, { id: 'note', label: 'ملاحظة' }], save: async (v, l) => { await call('shift_open', v); await done('فُتحت الوردية ✓', l); } });
const theShift = async (id) => (await call('shifts')).find((x) => x.id === id);
actions['shift-close'] = async (el, d) => {
  const x = await theShift(d.id);
  form({
    title: `إغلاق الوردية ${x.no}`, ok: 'أغلق الوردية', top: `${boxesHtml([['المتوقع في الدرج', stack(x.exp), 'hot'], [`المبيعات (${x.sales.count})`, stack(x.sales.total)]])}<p class="muted small">عدّ النقد في الدرج واكتبه. الفرق يظهر في التقرير.</p>`,
    fields: [{ id: 'counted', label: 'المعدود', t: 'sums', value: codes(add(x.exp, one(base(), 1))) }, { id: 'note', label: 'ملاحظة' }],
    change: (v, l) => { const n = v.counted, d = add(mapSums(n, (t) => Math.round(num(t) * 100)), neg(x.exp)); out(l, Object.keys(n).length ? (none(d) ? '<b class="green">مطابق</b>' : `<b>الفرق: ${rawSums(d)}</b>`) : ''); },
    save: async (v, l) => { const r = await call('shift_close', Object.assign(v, { id: d.id })); await done('أُغلقت الوردية ✓', l); shiftSheet(r); },
  });
};
const shiftSheet = (x) => preview({ title: `وردية ${x.no}`, file: `shift-${x.no}`, kind: '80mm', html: (k) => shiftHtml(x, k), extra: x.closed ? '' : `<div class="btns" style="margin-top:8px">${btn('shift-close', 'أغلق هذه الوردية', '', { id: x.id })}</div>` });
actions.shift = async (el, d) => shiftSheet(await theShift(d.id));

// ---------- دليل الحسابات والأصول ----------
const AK = [{ id: 'asset', name: 'أصول' }, { id: 'liability', name: 'التزامات' }, { id: 'equity', name: 'رأس المال' }, { id: 'income', name: 'إيرادات' }, { id: 'expense', name: 'مصاريف' }];
PAGES.books = {
  title: 'دليل الحسابات والأصول', short: 'الدفاتر', show: mgr,
  tabs: () => [['tree', 'دليل الحسابات'], ['assets', 'الأصول الثابتة']],
  async html(tab) {
    if (tab === 'tree') {
      const list = await call('accounts'), kids = (p) => list.filter((a) => (a.parent || '') === p);
      const node = (a, d) => it({ act: 'account', id: a.id }, `<span style="padding-right:${d * 18}px">${esc(a.name)}</span>`, `<span style="padding-right:${d * 18}px">${dots(a.id.length < 9 ? a.id : '', a.is_box ? (a.bank ? 'بنك' : 'صندوق') : '')}</span>`, none(a.total) ? '' : signed(a.kind === 'asset' || a.kind === 'expense' ? a.total : neg(a.total))) + kids(a.id).map((k) => node(k, d + 1)).join('');
      return `<div class="bar">${btn('account-form', icon('plus') + ' حساب جديد')}${btn('journal-form', 'قيد يدوي', 'light')}</div>${AK.map((k) => { const top = list.filter((a) => a.kind === k.id && !list.some((p) => p.id === a.parent)); return `<h3 class="sec">${k.name}</h3><div class="list">${top.map((a) => node(a, 0)).join('')}</div>`; }).join('')}`;
    }
    const list = await call('assets'), live = list.filter((a) => !a.disposed);
    return `<div class="bar">${btn('asset-form', icon('plus') + ' أصل جديد')}${btn('depreciate', 'إهلاك هذا الشهر', 'light')}</div>${boxesHtml([['القيمة الدفترية', stack(total(live, 'book'))]])}
      ${listOf(list, (a) => it({ act: 'asset', id: a.id }, esc(a.name), dots(esc(a.code), esc(a.category), 'اشتُري ' + dayStr(a.bought_at), `التكلفة ${money(a.cost, a.cur)}`, a.disposed ? '<span class="tag grey">بيع</span>' : ''), money(a.book, a.cur), a.disposed ? 'void' : ''), 'لا أصول. مثال: براد، مولدة، سيارة، رفوف.')}`;
  },
};
actions.account = async (el, d) => {
  const a = (await call('accounts')).find((x) => x.id === d.id);
  sheet(a.name, `${boxesHtml([['الرصيد', stack(a.total)]])}<div class="btns">${btn('report', 'كشف الحساب', '', { name: 'ledger', account: a.id })}${a.system ? '' : btn('account-form', 'تعديل', 'light', { id: a.id }) + btn('account-del', 'حذف', 'danger', { id: a.id })}</div>`);
};
actions['account-form'] = async (el, d) => {
  const list = await call('accounts'), a = list.find((x) => x.id === d.id) || {}, box = d.box || a.is_box, isNew = !a.id;
  form({
    title: isNew ? (box ? 'صندوق أو بنك جديد' : 'حساب جديد') : 'تعديل ' + a.name,
    fields: [{ id: 'name', label: 'الاسم', value: a.name, ph: box ? 'مثال: صندوق الفرع الثاني' : 'مثال: دعاية' }, box ? { id: 'bank', label: 'هذا حساب في بنك أو محفظة', t: 'check', value: a.bank } : { id: 'kind', label: 'النوع', t: 'select', list: AK, value: a.kind || 'expense', half: true }, box ? null : { id: 'parent', label: 'يتبع', t: 'select', list: list.filter((x) => !x.is_box && x.id !== a.id), value: a.parent, empty: 'تلقائي حسب النوع', half: true },
      isNew && !box ? { id: 'code', label: 'رمز الحساب', ph: 'اختياري', half: true } : null, box ? { id: 'cur', label: 'عملته', t: 'cur', value: a.cur, empty: 'كل العملات', hint: 'صندوق لعملة واحدة لا يقبل غيرها.' } : null, isNew && box ? { id: 'fixed', label: 'قيمة ما فيه بالعملات الأخرى', t: 'select', list: FIXED, hint: 'الثابتة تحفظ لكل مبلغ سعر يومه، ولو تغيّر الدولار بعده.' } : null, isNew && box ? { id: 'open', label: 'فيه الآن', t: 'sums' } : null],
    save: async (v, l) => { if (v.fixed !== undefined) v.fixed = !!v.fixed; await call('account_save', Object.assign({ id: a.id || '', kind: 'asset', is_box: !!box }, v)); if (!isNew) closeSheet(); await done('حُفظ ✓', l); },
  });
};
actions['account-del'] = async (el, d) => { if (!await ask('حذف هذا الحساب؟')) return; await call('account_delete', { id: d.id }); await done('حُذف ✓'); };
actions['asset-form'] = async (el, d) => {
  const a = d.id ? (await call('assets')).find((x) => x.id === d.id) : null;
  form({
    title: a ? 'تعديل ' + a.name : 'أصل جديد',
    fields: [{ id: 'name', label: 'الاسم', value: a && a.name, ph: 'مثال: براد عرض' }, { id: 'code', label: 'الرمز', value: a && a.code, half: true }, { id: 'category', label: 'الفئة', value: a && a.category, half: true, ph: 'أجهزة' }].concat(a ? [] : [{ id: 'cost', label: 'ثمنه', t: 'amount', half: true }, { id: 'cur', label: 'العملة', t: 'cur', value: 'USD', half: true }, { id: 'life_months', label: 'يُستهلك خلال (شهر)', t: 'int', value: '60', half: true }, { id: 'salvage', label: 'قيمته بعدها', t: 'amount', half: true }, { id: 'vendor', label: 'اشتريته ديناً من', t: 'party', kind: 'vendor', empty: 'دُفع نقداً' }, await boxField('من صندوق'), { id: 'date', label: 'تاريخ الشراء', t: 'date', value: today() }]),
    save: async (v, l) => { if (a) await call('asset_edit', Object.assign(v, { id: a.id })); else { if (v.date === today()) v.date = ''; await forced('asset_buy', v); } if (a) closeSheet(); await done('حُفظ ✓', l); },
  });
};
actions.asset = async (el, d) => {
  const a = (await call('assets')).find((x) => x.id === d.id);
  sheet(a.name, `${boxesHtml([['التكلفة', `<b>${money(a.cost, a.cur)}</b>`], ['استُهلك', `<b>${money(a.depreciated, a.cur)}</b>`], ['القيمة الآن', `<b>${money(a.book, a.cur)}</b>`]])}<p class="muted small">${dots(esc(a.code), esc(a.category), 'اشتُري ' + dayStr(a.bought_at), `على ${a.life} شهراً`)}</p><div class="btns">${btn('asset-form', 'تعديل', 'light', { id: a.id })}${a.disposed ? '' : btn('asset-sell', 'بيع أو إتلاف', 'danger', { id: a.id, cur: a.cur })}</div>`);
};
actions['asset-sell'] = async (el, d) => { const box = await boxField('إلى صندوق'); form({ title: 'بيع الأصل أو إتلافه', ok: 'سجّل', fields: [{ id: 'amount', label: `ثمن البيع (${esc(curName(d.cur))})`, t: 'amount', hint: 'صفر إن أُتلف بلا ثمن.' }, box], save: async (v, l) => { await call('asset_dispose', Object.assign(v, { id: d.id, amount: v.amount || '0' })); closeSheet(); await done('سُجّل ✓', l); } }); };
actions.depreciate = () => form({ title: 'تسجيل الإهلاك', ok: 'سجّل', top: '<p class="muted small">ينقص من قيمة كل أصل حصة الشهر. مرة واحدة لكل شهر.</p>', fields: [{ id: 'month', label: 'الشهر', t: 'month', value: monthIso() }], save: async (v, l) => { await call('depreciate', v); await done('سُجّل ✓', l); } });
