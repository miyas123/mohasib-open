// الزبائن والموردون: القوائم والكشوف والأقساط وأعمار الديون والتذكير.
'use strict';

const KINDS = [{ id: 'customer', name: 'زبون' }, { id: 'vendor', name: 'مورد' }, { id: 'both', name: 'زبون ومورد' }];
/** رصيد الطرف في القوائم: ما عليه ثم ما له */
function partyBal(c) {
  if (noDebt()) return '';
  const on = pos(c.total), of = add(pos(neg(c.total)), c.pay);
  return [none(on) ? '' : `<span class="red">عليه ${sumsHtml(on)}</span>`, none(of) ? '' : `<span class="green">له ${sumsHtml(of)}</span>`].filter(Boolean).join('<br>') || '<span class="muted small">مسوّى</span>';
}

PAGES.parties = {
  title: 'الزبائن والديون', short: 'الزبائن', live: true, show: () => !stockOnly(),
  tabs: () => [['customer', 'الزبائن'], can('purchase') ? ['vendor', 'الموردون'] : null].concat(noDebt() ? [] : [['inst', 'الأقساط'], boss() ? ['aging', 'أعمار الديون'] : null]).filter(Boolean),
  html(tab) {
    if (tab === 'inst') return `<div class="bar">${search('الاسم')}${fsel('st', [{ id: 'late', name: 'المتأخرة' }, { id: 'all', name: 'الكل مع المسددة' }], 'الحالة', 'غير المسددة')}${btn('inst-new', icon('plus') + ' خطة تقسيط')}</div><div id="list"></div>`;
    if (tab === 'aging') return `<div class="bar">${fsel('side', [{ id: 'p', name: 'ما علينا للموردين' }], 'النوع', 'ديون الزبائن')}${btn('remind', icon('chat') + ' تذكير المتأخرين')}</div><div id="list"></div>`;
    return `<div class="bar">${search('الاسم أو الهاتف')}${fsel('owe', [{ id: '1', name: 'عليهم أو لهم رصيد' }], 'الرصيد', 'كل الأسماء')}${btn('party-form', icon('plus') + (tab === 'vendor' ? ' مورد' : ' زبون'), '', { kind: tab })}${boss() ? btn('parties-csv', icon('file') + ' إكسل', 'light') : ''}</div><div id="list"></div>`;
  },
  async list(tab) {
    const f = flt();
    if (tab === 'inst') return instList(f);
    if (tab === 'aging') return agingHtml(await call('report', { name: 'aging', side: f.side || 'r' }), f.side);
    const r = await call('customers', { q: f.q || '', kind: tab }), rows = r.list.filter((c) => !f.owe || !none(c.total) || !none(c.pay));
    return `${noDebt() ? '' : boxesHtml(tab === 'vendor' ? [['علينا للموردين', stack(r.pay), 'hot'], ['عددهم', r.list.length]] : [['لنا على الزبائن', stack(r.total), 'hot'], ['عليهم رصيد', r.list.filter((c) => !none(pos(c.total))).length]])}
      ${listOf(rows, (c) => it({ act: 'party', id: c.id }, esc(c.name), dots(esc(c.phone), esc(c.grp), c.lim ? 'السقف ' + raw(c.lim, c.lim_cur) : ''), partyBal(c)), f.q ? 'لا اسم مطابق' : tab === 'vendor' ? 'لا موردين بعد' : 'لا زبائن بعد')}`;
  },
};
actions['parties-csv'] = async () => {
  const r = await call('customers', { q: '', kind: S.tab });
  return saveCsv(S.tab === 'vendor' ? 'vendors' : 'customers', [{ head: ['الاسم', 'الهاتف', 'العنوان', 'المجموعة', 'سقف الدين', 'عليه', 'له', 'ملاحظة'], rows: r.list.map((c) => [esc(c.name), esc(c.phone), esc(c.address), esc(c.grp), c.lim ? plain(c.lim) + ' ' + c.lim_cur : '', MS(pos(c.total)), MS(add(pos(neg(c.total)), c.pay)), esc(c.note)]) }]);
};

function agingHtml(r, side) {
  const rep = r.report || r, B = ['حتى 30 يوماً', '31–60', '61–90', 'أكثر من 90'];
  return tbl({ head: ['الاسم', 'الرصيد'].concat(B, 'أقدم دين'), rows: rep.rows.map((x) => ({ act: { act: 'party', id: x.party }, cells: [esc(x.name), M(x.balance, x.cur)].concat(x.buckets.map((b) => M(b, x.cur)), x.days + ' يوم') })) }) + (rep.rows.length ? '' : `<div class="empty">${side === 'p' ? 'لا ديون علينا' : 'لا ديون على الزبائن'}</div>`);
}

// ---------- بطاقة الطرف ----------
async function partyForm(p, cb) {
  const reps = mgr() ? await call('staff_names') : [], isNew = !p.id;
  form({
    title: isNew ? (p.kind === 'vendor' ? 'مورد جديد' : 'زبون جديد') : 'تعديل ' + p.name,
    fields: [
      { id: 'name', label: 'الاسم', value: p.name }, { id: 'phone', label: 'الهاتف (واتساب)', t: 'tel', value: p.phone, half: true }, { id: 'kind', label: 'النوع', t: 'select', list: can('purchase') ? KINDS : KINDS.slice(0, 1), value: p.kind || 'customer', half: true },
      { id: 'address', label: 'العنوان', value: p.address }, { id: 'group', label: 'المجموعة', value: p.grp, half: true, ph: 'مثال: محلات الحي' }, { id: 'tier', label: 'شريحة السعر', t: 'select', list: TIERS, value: p.tier || 1, half: true },
      mgr() ? { id: 'limit', label: 'سقف الدين', t: 'amount', value: p.lim ? plain(p.lim) : '', half: true, ph: 'بلا سقف' } : null, mgr() ? { id: 'limit_cur', label: 'عملة السقف', t: 'cur', value: p.lim_cur || base(), half: true } : null,
      mgr() && reps.length ? { id: 'rep', label: 'المندوب', t: 'select', list: reps, value: p.rep, empty: 'بلا مندوب', half: true } : null,
      isNew && mgr() ? { id: 'acc_cur', label: 'دينه مقابل الدولار', t: 'select', list: LINK(), empty: linkName(''), hint: 'وتغيّره من حسابه متى شئت.' } : null,
      isNew && mgr() ? { id: 'open', label: 'رصيد سابق', t: 'sums', hint: p.kind === 'vendor' ? 'ما علينا له' : 'ما عليه لنا' } : null,
      { id: 'note', label: 'ملاحظة', value: p.note },
    ],
    save: async (v, l) => {
      const r = await call('customer_save', Object.assign({ id: p.id || '' }, v));
      if (cb) { closeSheet(l); return cb({ id: r.id, name: v.name, kind: v.kind }); }
      await done('حُفظ ✓', l);
      if (isNew) await openParty(r.id);
    },
  });
}
actions['party-form'] = async (el, d) => partyForm(d.id ? el.closest('.sheet').c : { kind: d.kind });

actions.party = (el, d) => openParty(d.id, d.view);
async function openParty(id, view = 'st') {
  const l = sheet('الحساب', '<div data-party></div>', { wide: true });
  l.pf = { view, from: '', to: '' };
  l.refresh = async () => {
    const c = l.c = await call('customer', { id, from: l.pf.from, to: l.pf.to });
    l.querySelector('h2 span').textContent = c.name;
    l.querySelector('[data-party]').innerHTML = partyHtml(c, l.pf);
  };
  await l.refresh();
}
/** رصيد بعملة أخرى أو بعدة عملات: كم يساوي كله بالعملة الأساسية بسعر اليوم */
const equal = (m) => { const c = codes(m), v = allIn(m, base()); return !c.length || (c.length === 1 && c[0] === base()) || viewCur() === base() || v === null ? '' : `<small>${v < 0 ? 'له' : 'عليه'} ما يعادل ${raw(Math.abs(v), base())} بسعر اليوم</small>`; };
function partyHtml(c, f) {
  const cust = c.kind !== 'vendor', vend = c.kind !== 'customer', at = { party: c.id, name: c.name, acc: c.acc_cur };
  const b = [];
  if (cust) b.push(btn('money-form', 'قبض منه', '', Object.assign({ kind: 'payment' }, at)), btn('sell-new', 'فاتورة بيع', 'light', Object.assign({ mode: 'sale' }, at)));
  if (vend && mgr()) b.push(btn('money-form', 'دفع له', cust ? 'light' : '', Object.assign({ kind: 'vendor_payment' }, at)));
  if (vend && can('purchase')) b.push(btn('sell-new', 'فاتورة شراء', 'light', Object.assign({ mode: 'purchase' }, at)));
  if (mgr()) b.push(btn('money-form', 'رصيد سابق', 'light', Object.assign({ kind: cust ? 'debt' : 'vendor_debt' }, at)), btn('inst-new', 'تقسيط', 'light', Object.assign({ payable: cust ? '' : 1 }, at)));
  const plans = c.installments || [];
  const contact = c.phone ? `<div class="row small" style="margin-bottom:10px">${icon('chat')}<span class="grow num" style="text-align:right">${esc(c.phone)}</span>${btn('party-wa', 'واتساب', 'small light')}</div>` : '';
  const info = dots(esc(c.address), c.grp ? 'المجموعة: ' + esc(c.grp) : '', c.tier > 1 ? 'السعر: ' + (TIERS.find((t) => t.id === c.tier) || {}).name : '', c.lim ? 'سقف الدين ' + raw(c.lim, c.lim_cur) : '', esc(c.note));
  if (noDebt()) return `${contact}<p class="small muted">${info}</p><div class="btns">${b.join('')}</div>`;
  const link = `<div class="row small" style="margin-bottom:10px">${icon('coins')}<span class="grow">دينه مقابل الدولار: <b>${esc(linkName(c.acc_cur))}</b></span>${mgr() ? btn('party-link', 'تغيير', 'small light') : ''}</div>`;
  const rows = statementRows(c), open = !none(c.open);
  const st = `<div class="bar"><label class="fd">من<input class="f" type="date" data-change="party-date" data-k="from" value="${esc(f.from)}"></label><label class="fd">إلى<input class="f" type="date" data-change="party-date" data-k="to" value="${esc(f.to)}"></label>${btn('party-print', icon('print') + ' طباعة الكشف', 'light')}${btn('party-notice', icon('share') + ' إشعار رصيد', 'light')}</div>
    ${rows.length || open ? tbl({ head: ['التاريخ', 'البيان', 'عليه', 'له', 'الرصيد', ''], rows: (open ? [['', 'رصيد سابق', '', '', `<span>${dirText(c.open)}</span>`, '']] : []).concat(rows.map((r) => [dayStr(r.e.at), entryText(r.e), r.v > 0 ? raw(r.v, r.e.cur) : '', r.v < 0 ? raw(-r.v, r.e.cur) : '', `<span>${dirText(r.sum)}</span>`, entryBtn(r.e)])).reverse() }) : '<div class="empty">لا حركات في هذه الفترة</div>'}
    ${c.entries.some((e) => e.voided) ? `<details><summary class="small">العمليات الملغاة</summary><div class="list">${c.entries.filter((e) => e.voided).map((e) => it(null, entryText(e), when(e.at), raw(Math.abs(e.amount), e.cur), 'void')).join('')}</div></details>` : ''}`;
  return `${boxesHtml([['الرصيد', `<b>${partyBal(c)}</b>${equal(add(c.total, neg(c.pay)))}`]])}${link}${contact}${info ? `<p class="small muted" style="margin:6px 0">${info}</p>` : ''}<div class="btns" style="margin-bottom:10px">${b.join('')}</div>
    <div class="chips">${[['st', 'كشف الحساب'], ['inst', `الأقساط (${plans.length})`]].map(([k, t]) => `<button type="button" class="chip ${f.view === k ? 'on' : ''}" data-act="party-view" data-k="${k}">${t}</button>`).join('')}</div>
    ${f.view === 'inst' ? plans.map((p) => planHtml(p, c)).join('') || '<div class="empty">لا أقساط على هذا الحساب</div>' : st}
    <div class="btns" style="margin-top:10px">${btn('party-form', icon('edit') + ' تعديل البيانات', 'light', { id: c.id })}${mgr() ? btn('party-del', 'حذف الحساب', 'danger', { id: c.id }) : ''}</div>`;
}
/** هل يتغير دينه مع سعر الدولار أم يبقى ثابتاً. والرصيد الحالي يُحوَّل بقيد واحد إن أراد */
actions['party-link'] = (el) => {
  const c = el.closest('.sheet').c;
  form({
    title: 'دين ' + c.name + ' مقابل الدولار',
    top: '<p class="muted small">المتغيّر يُحفظ بالدولار، فيزيد بالليرة إن ارتفع سعره وينقص إن انخفض. والثابت يُحوَّل مرة واحدة بسعر يوم تسجيله ثم لا يتغير.</p>',
    fields: [{ id: 'acc_cur', label: 'ديونه الجديدة', t: 'select', list: LINK(), value: c.acc_cur, empty: linkName('') }, { id: 'acc_conv', label: 'ورصيده الحالي أيضاً، بسعر اليوم', t: 'check', value: true }],
    change: (v, l) => {
      const to = v.acc_cur, has = !!to && codes(c.total).concat(codes(c.pay)).some((x) => x !== to), a = allIn(c.total, to), b = allIn(c.pay, to);
      l.querySelector('#f-acc_conv').closest('.check').hidden = !has;
      out(l, has && v.acc_conv && a !== null && b !== null ? `<div class="row"><span>الآن: ${partyBal(c)}</span><span class="grow"></span><span>يصير: ${partyBal({ total: one(to, a), pay: one(to, b) })}</span></div>` : '');
    },
    save: async (v, l) => { await call('customer_save', { id: c.id, acc_cur: v.acc_cur, acc_conv: v.acc_conv }); await done('حُفظ ✓', l); },
  });
};
const entryBtn = (e) => (/^(sale|purchase)$/.test(e.kind) ? btn('doc', 'فتح', 'small light', { doc: e.kind, id: e.ref }) : /_return$/.test(e.kind) ? btn('doc', 'فتح', 'small light', { doc: 'return', id: e.ref }) : btn('voucher', 'فتح', 'small light', { id: e.ref }));
actions['party-view'] = (el, d) => { const l = el.closest('.sheet'); l.pf.view = d.k; return l.refresh(); };
actions['party-date'] = (el, d) => { const l = el.closest('.sheet'); l.pf[d.k] = el.value; return l.refresh(); };
actions['party-print'] = (el) => {
  const l = el.closest('.sheet'), c = l.c, f = l.pf, ms = (d) => (d ? new Date(d + 'T00:00:00').getTime() : 0);
  preview({ title: 'كشف حساب ' + c.name, file: 'statement', html: (k) => statementHtml(c, k, ms(f.from), ms(f.to)), text: () => balanceText(c), phone: c.phone });
};
const balanceText = (c) => {
  const on = pos(c.total), of = add(pos(neg(c.total)), c.pay);
  return `السلام عليكم ${c.name}،\nتحية طيبة من ${S.st.shop_name}\n${[none(on) ? '' : 'رصيدكم المستحق لنا: ' + textSums(on), none(of) ? '' : 'رصيدكم المستحق لكم علينا: ' + textSums(of)].filter(Boolean).join('\n') || 'حسابكم مسوّى بالكامل'}\nشكراً لتعاملكم معنا.`;
};
actions['party-notice'] = (el) => { const c = el.closest('.sheet').c; preview({ title: 'إشعار رصيد: ' + c.name, file: 'balance', html: (k) => noticeHtml(c, k), text: () => balanceText(c), phone: c.phone }); };
actions['party-wa'] = (el) => { const c = el.closest('.sheet').c; return whatsapp(c.phone, noDebt() ? '' : balanceText(c)); };
actions['party-del'] = async (el, d) => { if (!await ask('حذف هذا الحساب من القوائم؟ تبقى فواتيره وقيوده محفوظة.', 'حذف')) return; await call('customer_archive', { id: d.id }); await done('حُذف ✓'); };

// ---------- الأقساط ----------
const INST = { paid: ['مسدد', 'green'], late: ['متأخر', 'red'], partial: ['مسدد جزئياً', 'amber'], due: ['قادم', ''] };
function planHtml(p, c) {
  const act = (r) => (r.status === 'paid' ? '' : `${mgr() ? btn('inst-pay', p.payable ? 'دفع' : 'قبض', 'small', { plan: p.id, n: r.n, cur: p.cur, left: plain(r.amount - r.paid) }) + ' ' + btn('inst-edit', 'تعديل', 'small light', { plan: p.id, n: r.n, due: isoOf(r.due), note: r.note || '' }) : ''}${c.phone && !p.payable ? ' ' + btn('wa', icon('chat'), 'small light', { phone: c.phone, text: `السلام عليكم ${c.name}،\nتذكير ودي من ${S.st.shop_name} بخصوص القسط المستحق بتاريخ ${dayStr(r.due)}.\nالمبلغ المتبقي: ${fmtCur(r.amount - r.paid, p.cur)}\nشكراً لتعاونكم.` }) : ''}`);
  return `<div class="card"><div class="row"><h3 class="grow">${p.payable ? 'أقساط علينا' : 'خطة تقسيط'} ${raw(p.total, p.cur)} على ${p.count}</h3>${mgr() ? btn('inst-cancel', 'إلغاء الخطة', 'small danger', { id: p.id }) : ''}</div>
    <p class="small muted" style="margin:4px 0 8px">سُدّد ${raw(p.paid, p.cur)}، والباقي ${raw(p.left, p.cur)}${p.note ? ' · ' + esc(p.note) : ''}</p>
    ${tbl({ head: ['#', 'الاستحقاق', 'المبلغ', 'المسدد', 'الحالة', ''], rows: p.schedule.map((r) => [r.n, dayStr(r.due) + (r.note ? `<br><small>${esc(r.note)}</small>` : ''), raw(r.amount, p.cur), r.paid ? raw(r.paid, p.cur) : '—', `<span class="tag ${INST[r.status][1]}">${INST[r.status][0]}</span>`, act(r)]) })}</div>`;
}
async function instList(f) {
  const all = (await call('installments')).filter((p) => (!f.q || p.name.indexOf(f.q) >= 0) && (f.st === 'all' || p.left > 0) && (f.st !== 'late' || p.schedule.some((r) => r.status === 'late')));
  return listOf(all, (p) => {
    const next = p.schedule.find((r) => r.status !== 'paid');
    return it({ act: 'party', id: p.customer, view: 'inst' }, `${esc(p.name)}${p.payable ? ' <span class="tag amber">علينا</span>' : ''}`, dots(`${p.count} أقساط من ${raw(p.total, p.cur)}`, next ? 'التالي ' + dayStr(next.due) : '', next && next.status === 'late' ? '<span class="tag red">متأخر</span>' : ''), `الباقي<br>${money(p.left, p.cur)}`);
  }, 'لا أقساط');
}
actions['inst-new'] = async (el, d) => { const c = d.party ? el.closest('.sheet').c : {}; return form({
  title: 'خطة تقسيط', ok: 'أنشئ الخطة',
  top: '<p class="muted small">تقسّم ديناً موجوداً على الحساب إلى مواعيد. لا تضيف ديناً جديداً. لتقسيط فاتورة جديدة استعمل «على الحساب» في نقطة البيع.</p>',
  fields: [
    d.party ? null : { id: 'customer', label: 'الاسم', t: 'party', kind: '' }, { id: 'total', label: 'المبلغ المقسّط', t: 'amount', half: true }, { id: 'cur', label: 'العملة', t: 'cur', half: true, value: codes(d.payable ? c.pay : c.total)[0], hint: 'بالدولار: يتغير القسط بالليرة مع سعره. بغيره: ثابت.' },
    { id: 'count', label: 'عدد الأقساط', t: 'int', half: true, value: '3' }, { id: 'every', label: 'كل', t: 'select', half: true, list: [{ id: '7', name: 'أسبوع' }, { id: '14', name: 'أسبوعين' }], empty: 'شهر' },
    { id: 'first_due', label: 'أول قسط', t: 'date', value: isoOf(Date.now() + 30 * 86400000) }, { id: 'payable', label: 'هذه أقساط علينا لمورد', t: 'check', value: d.payable }, { id: 'note', label: 'ملاحظة' },
  ],
  save: async (v, l) => { if (d.party) v.customer = d.party; if (!v.customer) throw new Error('اختر الاسم'); await call('installment_plan', v); await done('حُفظت الخطة ✓', l); },
}); };
actions['inst-pay'] = async (el, d) => {
  const box = await boxField();
  form({ title: `تسديد القسط ${d.n}`, fields: [{ id: 'amount', label: 'المبلغ', t: 'amount', value: d.left, half: true }, { id: 'cur', label: 'العملة', t: 'cur', value: d.cur, half: true, hint: 'عملة أخرى تُحوَّل بسعر اليوم.' }, box, { id: 'note', label: 'ملاحظة' }], save: async (v, l) => { await forced('installment_pay', Object.assign(v, { plan: d.plan, n: d.n })); await done('سُدّد ✓', l); } });
};
actions['inst-edit'] = (el, d) => form({ title: `تعديل القسط ${d.n}`, fields: [{ id: 'due', label: 'تاريخ الاستحقاق', t: 'date', value: d.due }, { id: 'note', label: 'ملاحظة', value: d.note }], save: async (v, l) => { await call('installment_edit', Object.assign(v, { plan: d.plan, n: d.n })); await done('حُفظ ✓', l); } });
actions['inst-cancel'] = async (el, d) => { if (!await ask('إلغاء خطة التقسيط؟ يبقى الدين على الحساب كما هو.')) return; await call('installment_cancel', { id: d.id }); await done('أُلغيت الخطة ✓', null); };
