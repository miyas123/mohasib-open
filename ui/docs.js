// سجل الفواتير والمرتجعات، وعروض الأسعار والطلبيات، ونافذة المستند (معاينة، إرجاع، تعديل، إلغاء).
'use strict';

const DOCS = [{ id: 'sale', name: 'بيع' }, { id: 'purchase', name: 'شراء' }, { id: 'sale_return', name: 'مرتجع بيع' }, { id: 'purchase_return', name: 'مرتجع شراء' }];
const docName = (k) => (DOCS.find((d) => d.id === k) || {}).name || k;
const docKey = (k) => (/return/.test(k) ? 'return' : k); // اسم المستند في doc_get
const QSTATE = { open: ['مفتوح', ''], expired: ['انتهت مدته', 'amber'], done: ['صار فاتورة', 'green'], cancelled: ['ملغى', 'grey'] };

const docArgs = () => { const f = flt(); return { kind: f.kind || '', from: f.from === undefined ? daysAgo(29) : f.from, to: f.to || '', q: f.q || '' }; };

PAGES.docs = {
  title: 'الفواتير والعروض', short: 'الفواتير', live: true, show: () => !stockOnly(),
  tabs: () => [['invoices', 'الفواتير والمرتجعات'], ['quotes', 'عروض الأسعار والطلبيات']],
  html(tab) {
    if (tab === 'quotes') return `<div class="bar">${search('الرقم أو الاسم')}${fsel('st', Object.keys(QSTATE).map((k) => ({ id: k, name: QSTATE[k][0] })), 'الحالة', 'كل الحالات')}${btn('sell-new', icon('plus') + ' عرض سعر', '', { mode: 'quote' })}${can('purchase') ? btn('sell-new', icon('plus') + ' طلبية شراء', 'light', { mode: 'order' }) : ''}</div><div id="list"></div>`;
    return `<div class="bar">${search('رقم الفاتورة أو الاسم أو الموظف')}${can('purchase') ? fsel('kind', DOCS, 'النوع', 'كل الأنواع') : ''}${fdate('from', 'من', daysAgo(29))}${fdate('to', 'إلى')}${boss() ? btn('docs-csv', icon('file') + ' إكسل', 'light') : ''}</div><div id="list"></div>`;
  },
  async list(tab) {
    if (tab === 'quotes') {
      const f = flt(), rows = (await call('quotes')).filter((q) => (!f.st || q.status === f.st) && (!f.q || `${q.no} ${q.customer_name || ''}`.indexOf(f.q) >= 0));
      return listOf(rows, (q) => it({ act: 'doc', doc: 'quote', id: q.id }, `${q.is_order ? 'طلبية' : 'عرض'} ${esc(q.no)} · ${esc(q.customer_name || 'بلا اسم')}`, dots(when(q.at), esc(q.by), q.valid ? 'حتى ' + dayStr(q.valid) : '', `<span class="tag ${QSTATE[q.status][1]}">${QSTATE[q.status][0]}</span>`), docAmount(q.total, q.terms.bill)), 'لا عروض ولا طلبيات بعد');
    }
    const r = await call('invoices', docArgs()), s = r.summary;
    return `${boxesHtml([['صافي المبيعات', stack(s.sales), 'hot'], can('purchase') ? ['صافي المشتريات', stack(s.purchases)] : null, ['بيع على الحساب', stack(s.credit)], boss() ? ['ربح البضاعة', stack(s.profits)] : null, ['عدد المستندات', s.count]])}
      ${listOf(r.rows, docRow, 'لا فواتير في هذه الفترة')}${r.total > r.rows.length ? `<p class="muted small" style="padding:8px">تظهر أول ${r.rows.length} من ${r.total}. ضيّق الفترة لترى البقية.</p>` : ''}`;
  },
};
/** إجمالي المستند بعملته إن كانت له عملة واحدة */
const docAmount = (m, bill) => (bill ? money(bill.total, bill.cur) : sumsHtml(m));
const docRow = (d) => it({ act: 'doc', doc: docKey(d.doc), id: d.id }, `${docName(d.doc)} ${esc(d.no)} · ${esc(d.party_name || 'نقدي')}`,
  dots(when(d.at), esc(d.by), `${d.items} مواد`, d.credit ? '<span class="tag amber">على الحساب</span>' : '', d.returns ? '<span class="tag">فيها مرتجع</span>' : '', d.voided ? '<span class="tag red">ملغاة</span>' : '', boss() && d.profits && !d.voided ? `ربح ${sumsHtml(d.profits)}` : ''),
  docAmount(d.total, d.bill), d.voided ? 'void' : '');

actions['docs-csv'] = () => sheet('تصدير إلى إكسل', `<p class="muted">الفترة والمرشحات نفسها المعروضة في السجل.</p>${btn('docs-csv-do', 'الفواتير: سطر لكل فاتورة', 'big')}${btn('docs-csv-do', 'المواد: سطر لكل مادة في كل فاتورة', 'big light', { lines: 1 })}`);
actions['docs-csv-do'] = async (el, o) => {
  const r = await call('invoices', Object.assign(docArgs(), { limit: 5000 }));
  if (!o.lines) {
    await saveCsv('invoices', [{ head: ['النوع', 'الرقم', 'التاريخ', 'الاسم', 'الموظف', 'الدفع', 'الإجمالي', 'المدفوع', 'الربح', 'الحالة'], rows: r.rows.map((d) => [docName(d.doc), d.no, dayStr(d.at), esc(d.party_name || ''), esc(d.by), d.credit ? 'على الحساب' : 'نقدي', MS(d.total), MS(d.paid), MS(d.profits), d.voided ? 'ملغاة' : '']) }]);
  } else {
    const rows = [];
    for (const d of r.rows) (await call('doc_get', { doc: docKey(d.doc), id: d.id })).lines.forEach((l) => { const v = l.bill || l; rows.push([docName(d.doc), d.no, dayStr(d.at), esc(d.party_name || ''), esc(l.name), qtyPlain(l.packs || l.qty), esc(l.unit || ''), plain(v.price), l.bill && d.bill ? d.bill.cur : l.cur, plain(v.disc || 0), plain(v.total || 0), d.voided ? 'ملغاة' : '']); });
    await saveCsv('invoice-lines', [{ head: ['النوع', 'الرقم', 'التاريخ', 'الاسم', 'المادة', 'الكمية', 'الوحدة', 'السعر', 'العملة', 'الخصم', 'الإجمالي', 'الحالة'], rows }]);
  }
  closeSheet();
};

// ---------- نافذة المستند ----------
actions.doc = async (el, d) => docSheet(await call('doc_get', { doc: d.doc, id: d.id }));

/** feed: خرجت الآن من الحفظ، فتظهر كأنها تُطبع */
function docSheet(d, feed) {
  const inv = d.doc === 'sale' || d.doc === 'purchase', live = !d.voided && !d.cancelled, at = { doc: d.doc, id: d.id };
  const retPerm = d.doc === 'sale' ? 'return' : 'purchase';
  const b = [];
  if (inv && live && can(retPerm)) b.push(btn('doc-return', 'إرجاع مواد', 'light', at));
  if (inv && live && can('edit') && !(d.returns || []).some((r) => !r.voided)) b.push(btn('doc-edit', icon('edit') + ' تعديل', 'light', at));
  if (d.doc !== 'return') b.push(btn('doc-copy', 'نسخ إلى فاتورة جديدة', 'light', at));
  if (d.doc === 'quote' && live && d.status !== 'done') b.unshift(btn('doc-convert', d.is_order ? 'استلمت البضاعة: حوّلها إلى شراء' : 'حوّله إلى فاتورة بيع', '', at), btn('doc-edit', icon('edit') + ' تعديل', 'light', at), btn('quote-cancel', 'إلغاء', 'danger', at));
  if (d.doc !== 'quote' && live && can('delete')) b.push(btn('void', 'إلغاء ' + docTitle(d), 'danger', { id: d.id, what: `${docTitle(d)} رقم ${d.no}` }));
  if (d.customer || d.vendor) b.push(noDebt() ? '' : btn('party', 'حساب ' + esc(docParty(d)), 'light', { id: d.customer || d.vendor }));
  const profit = boss() && d.doc === 'sale' && live ? total(d.lines, (l) => one(l.cur, l.net - l.cv)) : {};
  const extra = `${!none(profit) ? `<p class="small muted" style="margin:8px 0">ربح هذه الفاتورة: ${signed(profit)} (لا يُطبع)</p>` : ''}${(d.returns || []).length ? `<h3 class="sec">المرتجعات</h3>${listOf(d.returns, (r) => it({ act: 'doc', doc: 'return', id: r.id }, `مرتجع ${esc(r.no)}`, when(r.at) + (r.voided ? ' · ملغى' : ''), docAmount(r.total, r.terms && r.terms.bill), r.voided ? 'void' : ''))}` : ''}<div class="btns" style="margin-top:8px">${b.join('')}</div>`;
  const l = preview({ title: `${docTitle(d)} رقم ${d.no}`, file: `${{ sale: 'invoice', purchase: 'purchase', return: 'return', quote: 'quote' }[d.doc]}-${d.no}`, html: (k) => docHtml(d, k), text: () => docText(d), phone: d.customer_phone || d.vendor_phone, extra, feed });
  l.doc = d;
  return l;
}
const theDoc = (el) => el.closest('.sheet').doc;
actions['doc-edit'] = (el) => docToCart(theDoc(el), 'edit');
actions['doc-copy'] = (el) => docToCart(theDoc(el), 'copy');
actions['doc-convert'] = (el) => docToCart(theDoc(el), 'convert');
actions['quote-cancel'] = async (el, d) => { if (!await ask('إلغاء هذا المستند؟')) return; await call('quote_cancel', { id: d.id }); await done('أُلغي ✓'); };

/** إلغاء أي عملية: يرجع المخزون والحساب كما كانا */
actions.void = async (el, d) => {
  if (!await ask(`إلغاء ${d.what || 'هذه العملية'}؟ يرجع المخزون والحسابات كما كانت، وتبقى في السجل ملغاة.`, 'إلغاء العملية')) return;
  await forced('void', { id: d.id });
  await done('أُلغيت ✓', d.keep ? null : undefined);
};

actions['doc-return'] = async (el) => {
  const d = theDoc(el), sale = d.doc === 'sale';
  const back = {}; // ما رُجع سابقاً من كل سطر
  (d.returns || []).filter((r) => !r.voided).forEach((r) => r.lines.forEach((l) => { const i = l.idx == null ? d.lines.findIndex((x) => x.item === l.item) : l.idx; back[i] = (back[i] || 0) + l.qty; }));
  const box = await boxField('الصندوق');
  form({
    title: `إرجاع من ${docTitle(d)} ${d.no}`, ok: 'حفظ المرتجع', wide: true,
    top: '<p class="muted small">اكتب الكمية المرتجعة بجانب كل مادة. تُحسب القيمة بسعر الفاتورة بعد خصمها.</p>',
    fields: d.lines.map((l, i) => {
      const left = l.qty - (back[i] || 0);
      return left > 0 ? { id: 'q' + i, label: `${l.name} (المتبقي ${qtyStr(left)}${l.packs ? ' قطعة' : ''})`, t: 'qty', half: true, ph: '0', after: btn('ret-all', 'الكل', 'small light', { i, q: qtyPlain(left) }) } : null;
    }).concat(docParty(d) ? { id: 'refund', label: sale ? 'كيف تعيد المبلغ؟' : 'كيف تسترد المبلغ؟', t: 'select', value: docCredit(d) ? 'credit' : 'cash', list: [{ id: 'cash', name: 'نقداً من الصندوق' }, { id: 'credit', name: sale ? 'يُخصم من دينه' : 'يُخصم مما علينا له' }] } : null, box),
    save: async (v, l) => {
      const lines = d.lines.map((x, i) => ({ item: x.item, idx: i, qty: v['q' + i] || '' })).filter((x) => num(x.qty) > 0);
      if (!lines.length) throw new Error('اكتب كمية مرتجعة واحدة على الأقل');
      const r = await call(sale ? 'sale_return' : 'purchase_return', { id: d.id, lines, refund: v.refund || 'cash', cash: v.cash });
      closeSheet(l);
      await done('حُفظ المرتجع ✓');
      docSheet(await call('doc_get', { doc: 'return', id: r.id }));
    },
  });
};
actions['ret-all'] = (el, d) => { $('#f-q' + d.i).value = d.q; };
