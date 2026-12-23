// محطة التقارير: كل تقرير يُعطي بطاقات وجداول، وتُعرض وتُطبع وتُصدَّر من المكان نفسه. عملة العرض من الشريط العلوي أو من هنا.
'use strict';

/** كل تقرير: اسم، شرح، مجموعة، مرشحات (f)، وbuild يعيد {boxes, tables}. all: متاح لموظف له صلاحية التقارير */
const accRow = (a, sign = 1) => ({ act: a.id ? { act: 'report', name: 'ledger', account: a.id } : null, cells: [esc(a.name), MS(sign < 0 ? neg(a.total) : a.total)] });
const plainRow = (r) => (r.act ? r : r.cells);
const REPORTS = {
  daily: { t: 'حركة اليوم', d: 'كل ما سُجّل، وما دخل الصندوق وخرج منه', g: 'المبيعات', f: ['day', 'who'], all: true, build: (r) => ({
    boxes: [['دخل الصندوق', stack(r.in)], ['خرج منه', stack(r.out)], ['الصافي', stack(add(r.in, neg(r.out))), 'hot']],
    tables: [{ head: ['الوقت', 'العملية', 'الطرف', 'الموظف', 'القيمة', 'الصندوق'], rows: r.rows.map((x) => [when(x.at), dots(JK[x.kind] || x.kind, x.no ? esc(x.no) : '', esc(x.memo)), esc(x.party_name || ''), esc(x.by), MS(x.doc_total), MS(x.total)]) }] }) },
  income: { t: 'الأرباح والخسائر', d: 'المبيعات والتكلفة والمصاريف وصافي الربح', g: 'المحاسبة', f: ['range'], build: (r) => {
    const sales = r.income.filter((a) => /^41(01|02|90|91)$/.test(a.id)), other = r.income.filter((a) => sales.indexOf(a) < 0), cogs = r.expense.filter((a) => a.id === '5101'), exp = r.expense.filter((a) => a.id !== '5101');
    const t = (l) => total(l, (a) => a.total), line = (name, m) => [`<b>${name}</b>`, MS(m)], ns = t(sales), g = add(ns, neg(t(cogs)));
    return { boxes: [['صافي المبيعات', stack(ns)], ['مجمل الربح', stack(g)], ['صافي الربح', stack(r.net), 'hot']],
      tables: [{ head: ['البند', 'المبلغ'], rows: sales.map((a) => plainRow(accRow(a))).concat([line('صافي المبيعات', ns)], cogs.map((a) => plainRow(accRow(a, -1))), [line('مجمل الربح', g)], other.map((a) => plainRow(accRow(a))), exp.map((a) => plainRow(accRow(a, -1)))), foot: ['صافي الربح', MS(r.net)] }] };
  } },
  balance: { t: 'الميزانية العمومية', d: 'ما يملكه المحل وما عليه', g: 'المحاسبة', f: ['to'], build: (r) => ({ boxes: [['الموجودات', stack(r.assets_total)], ['ما علينا', stack(r.liabilities_total)], ['حق صاحب المحل', stack(r.equity_total)], ['التوازن', r.balanced ? '<b class="green">متوازنة</b>' : '<b class="red">غير متوازنة</b>']],
    tables: [['assets', 'الموجودات', 1], ['liabilities', 'ما علينا', 0], ['equity', 'حقوق الملكية', 0]].map(([k, t]) => ({ title: t, head: ['الحساب', 'الرصيد'], rows: r[k].map((a) => plainRow(accRow(a))), foot: ['المجموع', MS(r[k + '_total'])] })) }) },
  trial: { t: 'ميزان المراجعة', d: 'رصيد أول المدة وحركتها وآخرها لكل حساب', g: 'المحاسبة', f: ['range'], build: (r) => ({ boxes: [['التوازن', r.balanced ? '<b class="green">متوازن</b>' : '<b class="red">غير متوازن</b>'], ['حركة الفترة', stack(r.move_dr)]],
    tables: [{ head: ['الرمز', 'الحساب', 'أول المدة: مدين', 'دائن', 'الحركة: مدين', 'دائن', 'آخر المدة: مدين', 'دائن'], rows: r.rows.map((a) => ({ act: { act: 'report', name: 'ledger', account: a.id }, cells: [a.id.length < 9 ? a.id : '', esc(a.name), MS(pos(a.open)), MS(pos(neg(a.open))), MS(a.dr), MS(a.cr), MS(pos(a.total)), MS(pos(neg(a.total)))] })), foot: ['', 'المجموع', MS(r.open_dr), MS(r.open_cr), MS(r.move_dr), MS(r.move_cr), MS(r.dr), MS(r.cr)] }] }) },
  ledger: { t: 'دفتر الأستاذ', d: 'حركات حساب أو صندوق مع رصيده', g: 'المحاسبة', f: ['account', 'range'], build: (r) => ({ sub: r.name, boxes: [['رصيد سابق', stack(r.open)], ['الرصيد الآن', stack(r.total), 'hot']],
    tables: [{ head: ['التاريخ', 'العملية', 'الطرف', 'مدين', 'دائن', 'الرصيد'], rows: r.lines.map((l) => ({ act: { act: 'journal-open', id: l.id, kind: l.kind, ref: l.ref }, cells: [dayStr(l.at), dots(JK[l.kind] || l.kind, l.no ? esc(l.no) : '', esc(l.memo)), esc(l.party_name || ''), l.amount > 0 ? M(l.amount, l.cur) : '', l.amount < 0 ? M(-l.amount, l.cur) : '', M(l.balance, l.cur)] })) }] }) },
  journal: { t: 'دفتر اليومية', d: 'القيود المحاسبية لكل عملية', g: 'المحاسبة', f: ['range'], build: (r) => ({ tables: [{ head: ['التاريخ', 'العملية', 'الحساب', 'مدين', 'دائن'], rows: r.reduce((o, j) => o.concat(j.lines.map((l, i) => [i ? '' : dayStr(j.at), i ? '' : dots(JK[j.kind] || j.kind, j.no ? esc(j.no) : '', esc(j.memo), j.voided ? 'ملغاة' : ''), dots(esc(l.name), esc(l.party_name)), l.amount > 0 ? M(l.amount, l.cur) : '', l.amount < 0 ? M(-l.amount, l.cur) : ''])), []) }] }) },
  cash: { t: 'التدفق النقدي', d: 'من أين دخل النقد وأين خرج', g: 'المحاسبة', f: ['range'], build: (r) => ({ boxes: [['دخل', stack(r.in)], ['خرج', stack(r.out)], ['الصافي', stack(add(r.in, neg(r.out))), 'hot']], tables: [{ head: ['النوع', 'العملة', 'دخل', 'خرج'], rows: r.rows.map((x) => [JK[x.kind] || x.kind, esc(curName(x.cur)), M(x.cash_in, x.cur), M(x.cash_out, x.cur)]) }] }) },
  profit_items: { t: 'الربح حسب المادة', d: 'ما بيع من كل مادة وربحها', g: 'المبيعات', f: ['range'], build: (r) => { const s = (k) => stack(total(r, k)); return { boxes: [['المبيعات', s('revenue')], ['التكلفة', s('cost')], ['الربح', s('profit'), 'hot']], tables: [{ head: ['المادة', 'الكمية', 'المبيعات', 'التكلفة', 'الربح', 'النسبة'], rows: r.map((x) => ({ act: { act: 'item', id: x.item }, cells: [esc(x.name), qtyStr(x.qty), M(x.revenue, x.cur), M(x.cost, x.cur), M(x.profit, x.cur), x.revenue ? Math.round(x.profit / x.revenue * 100) + '%' : ''] })) }] }; } },
  reps: { t: 'المندوبون والعمولات', d: 'مبيعات كل موظف وقبضه وعمولته', g: 'المبيعات', f: ['range'], build: (r) => ({ tables: [{ head: ['الموظف', 'الفواتير', 'الصافي', 'المرتجع', 'قبض', 'العمولة %', 'العمولة'], rows: r.map((x) => [esc(x.name), x.count, MS(x.total), MS(x.returns), MS(x.collected), plain(x.pct) + '%', MS(x.commission)]) }] }) },
  discounts: { t: 'الخصومات', d: 'كل فاتورة فيها خصم، ومجموع ما أعطيتَه وأخذتَه', g: 'المبيعات', f: ['range'], build: (r) => ({ boxes: [['خصم أعطيتَه', stack(r.totals.sale), 'hot'], ['خصم أخذتَه من الموردين', stack(r.totals.purchase)]],
    tables: [{ head: ['التاريخ', 'المستند', 'الاسم', 'الموظف', 'الخصم'], rows: r.rows.map((x) => ({ act: { act: 'doc', doc: docKey(x.doc), id: x.id }, cells: [dayStr(x.at), `${docName(x.doc)} ${esc(x.no)}`, esc(x.party_name || 'نقدي'), esc(x.by), MS(x.total)] })) }] }) },
  aging: { t: 'أعمار ديون الزبائن', d: 'الديون حسب قِدمها', g: 'الديون', all: true, debt: true, args: { side: 'r' }, build: agingRep },
  aging_p: { t: 'ديون الموردين', d: 'ما علينا حسب قِدمه', g: 'الديون', core: 'aging', args: { side: 'p' }, build: agingRep },
  overdue: { t: 'المتأخرون عن الدفع', d: 'زبائن فات موعدهم أو طال دينهم', g: 'الديون', f: ['days'], days: 30, all: true, debt: true, build: (r) => ({ tables: [{ head: ['الاسم', 'الهاتف', 'المبلغ', 'متأخر', 'السبب'], rows: r.map((x) => ({ act: { act: 'party', id: x.id }, cells: [esc(x.name), esc(x.phone), MS(x.total), x.days + ' يوم', esc(x.why)] })) }] }) },
  installments: { t: 'الأقساط المستحقة', d: 'كل الأقساط التي لم تُسدَّد', g: 'الديون', f: [], all: true, debt: true, build: (r) => ({ tables: [{ head: ['الاسم', 'القسط', 'الاستحقاق', 'المبلغ', 'لنا أو علينا'], rows: instRows(r).map((x) => ({ act: { act: 'party', id: x.customer, view: 'inst' }, cells: [esc(x.name), x.n, dayStr(x.due), M(x.amount, x.cur), x.payable ? 'علينا' : 'لنا'] })) }] }) },
  inventory: { t: 'قيمة المخزون', d: 'الكميات وقيمتها بالتكلفة', g: 'المخزون', f: ['wh', 'method'], build: (r) => ({ boxes: [['القيمة بالتكلفة', stack(r.total), 'hot'], ['قيمة البيع', stack(total(r.rows, (i) => one(i.cur, Math.round(i.price * i.qty / 1000))))]], tables: [{ head: ['المادة', 'الفئة', 'الكمية', 'التكلفة', 'السعر', 'القيمة'], rows: r.rows.map((i) => ({ act: { act: 'item', id: i.id }, cells: [esc(i.name), esc(i.category), `${qtyStr(i.qty)} ${esc(i.unit)}`, M(i.cost, i.cur), M(i.price, i.cur), M(i.value, i.cur)] })) }] }) },
  low_stock: { t: 'نواقص المخزون', d: 'مواد وصلت إلى حدها الأدنى', g: 'المخزون', all: true, build: (r) => ({ tables: [{ head: ['المادة', 'الفئة', 'الرف', 'الموجود', 'الحد الأدنى'], rows: r.map((i) => ({ act: { act: 'item', id: i.id }, cells: [esc(i.name), esc(i.category), esc(i.shelf), `${qtyStr(i.qty)} ${esc(i.unit)}`, qtyStr(i.min_qty)] })) }] }) },
  slow: { t: 'المواد الراكدة', d: 'مواد لم تُبع منذ مدة', g: 'المخزون', f: ['days'], days: 60, all: true, build: (r) => ({ tables: [{ head: ['المادة', 'الكمية', 'آخر بيع'].concat(boss() ? ['القيمة'] : []), rows: r.map((i) => ({ act: { act: 'item', id: i.id }, cells: [esc(i.name), `${qtyStr(i.qty)} ${esc(i.unit)}`, i.last_sale ? dayStr(i.last_sale) : 'لم تُبع'].concat(boss() ? [M(Math.round((i.cost || 0) * i.qty / 1000), i.cur)] : []) })) }] }) },
  expiry: { t: 'قرب انتهاء الصلاحية', d: 'مواد تنتهي خلال مدة', g: 'المخزون', f: ['days'], days: 30, all: true, build: (r) => ({ tables: [{ head: ['المادة', 'الكمية', 'تنتهي', 'الرف'], rows: r.map((i) => ({ act: { act: 'item', id: i.id }, cells: [esc(i.name), `${qtyStr(i.qty)} ${esc(i.unit)}`, `${dateStr(i.expiry)}${i.expiry < today() ? ' <span class="tag red">انتهت</span>' : ''}`, esc(i.shelf)] })) }] }) },
  payroll: { t: 'كشف الرواتب', d: 'الرواتب والمدفوع والسلف لشهر', g: 'الموظفون', f: ['month'], build: (r) => ({ tables: [{ head: ['الموظف', 'الراتب', 'دُفع', 'الباقي', 'سلف عليه'], rows: r.filter((x) => x.active || x.paid).map((x) => [esc(x.name), M(x.salary, x.cur), M(x.paid, x.cur), M(Math.max(0, x.salary - x.paid), x.cur), M(x.advances, x.cur)]) }] }) },
  assets: { t: 'الأصول والإهلاك', d: 'قيمة كل أصل الآن', g: 'المحاسبة', build: (r) => ({ tables: [{ head: ['الأصل', 'الفئة', 'الشراء', 'التكلفة', 'استُهلك', 'القيمة الآن'], rows: r.map((a) => [esc(a.name), esc(a.category), dayStr(a.bought_at), M(a.cost, a.cur), M(a.depreciated, a.cur), M(a.book, a.cur)]) }] }) },
};
function agingRep(r) {
  const B = ['حتى 30 يوماً', '31–60', '61–90', 'أكثر من 90'];
  return { boxes: [['المجموع', stack(total(r.rows, 'balance')), 'hot']], tables: [{ head: ['الاسم', 'الهاتف', 'الرصيد'].concat(B, 'أقدم دين'), rows: r.rows.map((x) => ({ act: { act: 'party', id: x.party }, cells: [esc(x.name), esc(x.phone), M(x.balance, x.cur)].concat(x.buckets.map((b) => M(b, x.cur)), x.days + ' يوم') })) }] };
}
/** التقرير يعيد أقساطاً مفردة، أو خططاً لكل منها جدول */
const instRows = (r) => r.reduce((o, p) => o.concat(p.schedule ? p.schedule.filter((x) => x.status !== 'paid').map((x) => ({ customer: p.customer, name: p.name, n: x.n, due: x.due, amount: x.amount - x.paid, cur: p.cur, payable: p.payable })) : [p]), []).sort((a, b) => a.due - b.due);

const myReports = () => Object.keys(REPORTS).filter((k) => boss() || k === 'daily' || (REPORTS[k].all && can('reports') && !(REPORTS[k].debt && noDebt())));

PAGES.reports = {
  title: 'التقارير', short: 'التقارير', live: true, show: () => !stockOnly(),
  async html() {
    const f = flt(), r = REPORTS[f.name];
    if (!r) {
      const mine = myReports(), groups = mine.map((k) => REPORTS[k].g).filter((g, i, a) => a.indexOf(g) === i);
      return groups.map((g) => `<h3 class="sec">${g}</h3><div class="list">${mine.filter((k) => REPORTS[k].g === g).map((k) => it({ act: 'report', name: k }, REPORTS[k].t, REPORTS[k].d)).join('')}</div>`).join('');
    }
    const has = (k) => (r.f || []).indexOf(k) >= 0;
    const accs = has('account') ? (await call('accounts')).filter((a) => a.id.length > 2) : [], people = has('who') && boss() ? await call('staff_names') : [];
    if (has('account') && !f.account) f.account = '1101';
    return `<div class="bar">${btn('report-list', icon('back') + ' كل التقارير', 'light')}${has('account') ? fsel('account', accs, 'الحساب') : ''}${has('day') ? fdate('from', 'من', today()) + fdate('to', 'إلى', '') : ''}${has('range') ? fdate('from', 'من', firstOfMonth()) + fdate('to', 'إلى') : ''}${has('to') ? fdate('to', 'حتى') : ''}
      ${has('month') ? `<input class="f auto" type="month" data-filter="month" value="${esc(f.month || monthIso())}" aria-label="الشهر">` : ''}${has('days') ? `<label class="fd">الأيام<input class="f num" style="width:80px" type="search" inputmode="numeric" data-filter="days" value="${esc(f.days || r.days)}"></label>` : ''}${people.length ? fsel('who', people, 'الموظف', 'كل الموظفين') : ''}
      ${has('wh') && multiWh() ? fsel('wh', await call('warehouses'), 'المستودع', 'كل المستودعات') : ''}${has('method') ? fsel('method', [{ id: 'fifo', name: 'بتكلفة آخر شراء (FIFO)' }], 'طريقة التقييم', 'بمتوسط التكلفة') : ''}</div>
      <div class="btns" style="margin-bottom:10px">${btn('report-print', icon('print') + ' طباعة أو PDF', 'light')}${btn('report-csv', icon('file') + ' إكسل', 'light')}</div><h2 style="font-size:18px;margin-bottom:8px">${r.t}</h2><div id="list"></div>`;
  },
  async list() {
    const r = await buildReport();
    return (r.boxes ? boxesHtml(r.boxes) : '') + r.tables.map((t) => tbl(Object.assign({}, t, { rows: t.rows.slice(0, 1000) }))).join('') + (r.tables.some((t) => t.rows.length > 1000) ? '<p class="muted small">يظهر أول 1000 سطر. ملف إكسل فيه الكل.</p>' : '');
  },
};
async function buildReport() {
  const f = flt(), r = REPORTS[f.name];
  if (!r) return { tables: [] };
  const a = Object.assign({ name: r.core || f.name }, r.args), has = (k) => (r.f || []).indexOf(k) >= 0;
  if (has('day')) { a.from = f.from === undefined ? today() : f.from || '2000-01-01'; a.to = f.to || ''; }
  if (has('range')) { a.from = f.from === undefined ? firstOfMonth() : f.from || '2000-01-01'; a.to = f.to || ''; }
  if (has('to')) a.to = f.to || '';
  if (has('month')) a.month = f.month || monthIso();
  if (has('days')) a.days = String(f.days || r.days);
  ['account', 'party', 'who', 'wh', 'method'].forEach((k) => { if (f[k] && has(k === 'party' ? 'account' : k)) a[k] = f[k]; });
  const res = await call('report', a), b = r.build(res.report);
  b.period = has('range') || has('day') ? `من ${a.from === '2000-01-01' ? 'البداية' : dateStr(a.from)} إلى ${dateStr(a.to || today())}` : has('month') ? 'شهر ' + dateStr(a.month) : 'حتى ' + dateStr(a.to || today());
  if (b.sub) b.period = b.sub + '، ' + b.period;
  return b;
}
actions.report = (el, d) => go('reports', '', Object.assign({ name: d.name }, d.account ? { account: d.account } : {}));
actions['report-list'] = () => { S.flt['reports/'] = {}; return render(); };
actions['report-csv'] = async () => saveCsv(flt().name, (await buildReport()).tables);
actions['report-print'] = async () => { const b = await buildReport(); return tablePreview(REPORTS[flt().name].t, b.period, b.tables, b.boxes || []); };
actions['journal-open'] = (el, d) => (/^(sale|purchase)$/.test(d.kind) ? actions.doc(el, { doc: d.kind, id: d.ref || d.id }) : /_return$/.test(d.kind) ? actions.doc(el, { doc: 'return', id: d.ref || d.id }) : openVoucher(d.id));

const shopNow = () => ({ name: S.st.shop_name, phone: S.st.phone, address: S.st.address, tax_no: S.st.tax_no, logo: S.st.logo });
/** معاينة أي جداول على ورق A4 */
function tablePreview(title, sub, tables, boxes) {
  const t = (x) => `${x.title ? `<h3 style="margin:12px 0 4px;font-size:15px">${esc(x.title)}</h3>` : ''}<table class="items" style="margin-top:8px"><thead><tr>${x.head.map((h) => `<th>${esc(h)}</th>`).join('')}</tr></thead><tbody>${x.rows.map((r) => `<tr>${(r.cells || r).map((c) => `<td>${cellHtml(c)}</td>`).join('')}</tr>`).join('')}${x.foot ? `<tr class="foot">${x.foot.map((c) => `<td>${cellHtml(c)}</td>`).join('')}</tr>` : ''}</tbody></table>`;
  const b = boxes.filter(Boolean).length ? `<table style="margin-top:10px"><tr>${boxes.filter(Boolean).map((x) => `<td class="box" style="border:1px solid #ccc"><div class="s">${esc(x[0])}</div><div class="b">${x[1].replace ? x[1].replace(/<\/b><b[^>]*>/g, '</b> + <b>') : x[1]}</div></td>`).join('')}</tr></table>` : '';
  preview({ title, file: 'report', a4: true, html: () => paper('A4', shopNow(), title, `<div class="s">${esc(sub)}</div><div class="s">طُبع ${dayStr(Date.now())}</div>`, b + tables.map(t).join('')) });
}
