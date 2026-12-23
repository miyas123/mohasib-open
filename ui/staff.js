// الموظفون: حساباتهم وصلاحياتهم ورواتبهم، مراجعة عملياتهم، وسجل كل ما جرى.
'use strict';

const PERM_NAMES = [['price', 'تعديل السعر وقت البيع'], ['discount', 'إعطاء خصم'], ['purchase', 'تسجيل المشتريات والدفع للموردين'], ['return', 'تسجيل المرتجعات'], ['edit', 'تعديل فواتيره'], ['delete', 'إلغاء عملياته'], ['expense', 'تسجيل المصاريف'], ['reports', 'رؤية تقارير المخزون والديون']];

PAGES.staff = {
  title: 'الموظفون', short: 'الموظفون', live: true, show: () => mgr(),
  tabs: () => [['list', 'الموظفون'], ['review', 'المراجعة' + (S.st.review ? ` (${S.st.review})` : '')], ['audit', 'سجل العمليات']],
  async html(tab) {
    if (tab === 'list') {
      const m = flt().month || monthIso(), list = await call('staff', { month: m });
      const s = (k) => stack(total(list.filter((x) => x.active || x.paid), k));
      return `<div class="bar">${btn('staff-form', icon('plus') + ' موظف')}<input class="f auto" type="month" data-filter="month" value="${esc(m)}" aria-label="الشهر">${btn('report', 'كشف الرواتب', 'light', { name: 'payroll' })}${btn('report', 'العمولات', 'light', { name: 'reps' })}</div>
        ${list.length ? boxesHtml([['رواتب الشهر', s('salary')], ['دُفع منها', s('paid')], ['سلف على الموظفين', s('advances')]]) : ''}
        ${listOf(list, (x) => it({ act: 'staff', id: x.id }, `${esc(x.name)} ${x.active ? '' : '<span class="tag grey">متوقف</span>'}${x.manager ? '<span class="tag green">مدير</span>' : ''}`, dots(x.has_pin ? 'يدخل برمزه' : 'بلا رمز دخول', x.commission ? `عمولة ${plain(x.commission)}%` : '', esc(x.phone)), x.salary ? `${money(x.salary, x.cur)}<br><span class="tag ${x.paid >= x.salary ? 'green' : 'amber'}">${x.paid >= x.salary ? 'قُبض' : x.paid ? 'باقي ' + raw(x.salary - x.paid, x.cur) : 'لم يُقبض'}</span>` : ''), 'أضف موظفيك: لكلٍّ راتبه وصلاحياته ورمز دخوله')}`;
    }
    if (tab === 'review') {
      const list = await call('review_queue');
      return `<p class="muted small" style="margin-bottom:8px">ما سجّله الموظفون ولم تراجعه بعد. المراجعة لا تغيّر شيئاً، هي علامتك أنك رأيته.</p>${list.length ? `<div class="btns" style="margin-bottom:8px">${btn('review-all', `راجعتُ الكل (${list.length})`)}</div>` : ''}
        ${listOf(list, (r) => auditRow(r, true), 'لا شيء ينتظر المراجعة')}`;
    }
    return `<div class="bar">${search('كلمة من العملية أو اسم من سجّلها')}</div><div id="list"></div>`;
  },
  async list(tab) {
    if (tab !== 'audit') return '';
    const f = flt(), n = f.n || 100, list = await call('audit', { limit: n + 1, offset: 0, q: f.q || '' });
    return listOf(list.slice(0, n), (r) => auditRow(r), 'لا عمليات') + (list.length > n && n < 900 ? btn('audit-more', 'أظهر المزيد', 'big light') : '');
  },
};
const auditRow = (r, review) => `<div class="it ${r.voided ? 'void' : ''}"><span class="grow"><span class="name">${esc(r.text)}</span><small>${dots(when(r.at), esc(r.by), r.rec - r.at > 6e4 ? 'سُجّلت ' + when(r.rec) : '', r.voided ? '<span class="tag red">ملغاة</span>' : '', r.warn ? `<span class="tag amber wrap">${esc(r.warn)}</span>` : '', r.employee && r.reviewed ? '<span class="tag green">روجعت</span>' : '')}</small></span>
  ${review ? btn('review-one', 'راجعتُها', 'small', { id: r.id }) : ''}${r.voidable && !r.voided ? btn('void', 'إلغاء', 'small danger', { id: r.id, what: 'هذه العملية: ' + r.text, keep: 1 }) : ''}</div>`;
actions['audit-more'] = () => { flt().n = (flt().n || 100) + 200; return refreshList(); };
actions['review-one'] = async (el, d) => { await call('review', { id: d.id }); await done(null, null); };
actions['review-all'] = async () => { const ids = (await call('review_queue')).map((r) => r.id); await call('review', { ids }); await done('رُوجعت ✓', null); };

const staffOne = async (id) => (await call('staff', { month: (S.flt['staff/list'] || {}).month || monthIso() })).find((x) => x.id === id);
actions.staff = async (el, d) => {
  const l = sheet('الموظف', '<div data-st></div>');
  l.refresh = async () => {
    const x = await staffOne(d.id), m = (S.flt['staff/list'] || {}).month || monthIso();
    l.querySelector('h2 span').textContent = x.name;
    const perms = x.perms.split(',').filter(Boolean);
    l.querySelector('[data-st]').innerHTML = `${boxesHtml([['الراتب', `<b>${money(x.salary, x.cur)}</b>`], [`دُفع لشهر ${dateStr(m)}`, `<b>${money(x.paid, x.cur)}</b>`], ['سلف عليه', `<b>${money(x.advances, x.cur)}</b>`]])}
      <p class="small" style="margin-bottom:10px">${x.manager ? 'مدير: يرى كل شيء' : perms.length ? 'مسموح له: ' + PERM_NAMES.filter((p) => perms.indexOf(p[0]) >= 0).map((p) => p[1]).join('، ') : 'يبيع ويقبض فقط'}</p>
      <div class="btns">${btn('salary-form', 'صرف راتب', '', { id: x.id })}${btn('advance-form', 'سلفة', 'light', { id: x.id })}${btn('staff-form', icon('edit') + ' تعديل', 'light', { id: x.id })}${btn('report', 'ما سجّله', 'light', { name: 'daily' })}</div>`;
  };
  await l.refresh();
};
actions['staff-form'] = async (el, d) => {
  const x = d.id ? await staffOne(d.id) : { active: true, perms: '', cur: base() }, perms = x.perms.split(','), w = multiWh() ? await call('warehouses') : [], boxes = (await call('boxes')).filter((b) => !b.bank);
  form({
    title: d.id ? 'تعديل ' + x.name : 'موظف جديد', wide: true,
    fields: [
      { id: 'name', label: 'الاسم', value: x.name, half: true }, { id: 'phone', label: 'الهاتف', t: 'tel', value: x.phone, half: true },
      { id: 'salary', label: 'الراتب الشهري', t: 'amount', value: x.salary ? plain(x.salary) : '', half: true }, { id: 'cur', label: 'العملة', t: 'cur', value: x.cur, half: true },
      { id: 'commission', label: 'عمولة من مبيعاته %', t: 'amount', value: x.commission ? plain(x.commission) : '', half: true },
      { id: 'pin', label: 'رمز الدخول', t: 'pin', half: true, ph: x.has_pin ? 'محفوظ، اكتب لتغييره' : '4 أرقام أو أكثر', hint: x.has_pin ? 'اكتب - لإلغاء دخوله.' : 'يدخل به على هذا الجهاز وعلى جهازه.' },
      w.length ? { id: 'wh', label: 'يبيع من مستودع', t: 'select', list: w, empty: 'الرئيسي', value: x.wh, half: true } : null, boxes.length > 2 ? { id: 'cash', label: 'صندوقه', t: 'select', list: boxes, empty: 'صندوق المحل', value: x.cash, half: true } : null,
      { t: 'html', html: '<b>ما يُسمح له به</b><p class="muted small">البيع والقبض مسموحان دائماً. التكلفة والأرباح لا يراها إلا المدير.</p>' }].concat(PERM_NAMES.map(([k, t]) => ({ id: 'p_' + k, label: t, t: 'check', value: perms.indexOf(k) >= 0, half: true })),
      { id: 'manager', label: 'مدير: يرى التكلفة والأرباح والتقارير كلها', t: 'check', value: x.manager }, { id: 'active', label: 'يعمل حالياً', t: 'check', value: x.active }),
    save: async (v, l) => {
      const perms = PERM_NAMES.map((p) => p[0]).filter((k) => v['p_' + k]);
      PERM_NAMES.forEach((p) => { delete v['p_' + p[0]]; });
      await call('staff_save', Object.assign(v, { id: d.id || '', perms }));
      await done('حُفظ ✓', l);
    },
  });
};
actions['salary-form'] = async (el, d) => {
  const x = await staffOne(d.id), left = Math.max(0, x.salary - x.paid), ded = Math.min(left, Math.max(0, x.advances));
  form({
    title: 'صرف راتب ' + x.name, ok: 'اصرف',
    fields: [{ id: 'month', label: 'عن شهر', t: 'month', value: (S.flt['staff/list'] || {}).month || monthIso() }, { id: 'amount', label: `الراتب المستحق (${symOf(x.cur)})`, t: 'amount', half: true, value: plain(left) }, { id: 'deduct', label: 'يُخصم منه للسلف', t: 'amount', half: true, value: ded ? plain(ded) : '', hint: x.advances > 0 ? `عليه سلف ${raw(x.advances, x.cur)}` : '' }, await boxField('من صندوق'), { id: 'note', label: 'ملاحظة' }],
    change: (v, l) => out(l, `يُدفع له نقداً: <b>${raw(Math.max(0, num(v.amount) * 100 - num(v.deduct) * 100), x.cur)}</b>`),
    save: async (v, l) => { await forced('salary_pay', Object.assign(v, { staff: x.id })); await done('صُرف الراتب ✓', l); },
  });
};
actions['advance-form'] = async (el, d) => { const x = await staffOne(d.id), box = await boxField('من صندوق'); form({ title: 'سلفة إلى ' + x.name, ok: 'سجّل السلفة', fields: [{ id: 'amount', label: `المبلغ (${symOf(x.cur)})`, t: 'amount' }, box, { id: 'note', label: 'ملاحظة' }], save: async (v, l) => { await forced('advance', Object.assign(v, { staff: x.id })); await done('سُجّلت السلفة ✓', l); } }); };
