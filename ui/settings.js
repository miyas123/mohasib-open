// الإعدادات: بيانات المحل، سعر الصرف، النسخ الاحتياطي، الأجهزة، وطريقة الاستعمال.
'use strict';

PAGES.settings = {
  title: 'الإعدادات', short: 'الإعدادات', live: true,
  tabs: () => (mgr() ? [['shop', 'المحل'], ['backup', 'النسخ الاحتياطي'], ['devices', 'الأجهزة']] : []),
  async html(tab) {
    const st = S.st;
    if (!mgr()) {
      return `<div class="card"><b>${esc(st.user.name)}</b><p class="muted">${esc(st.shop_name)}</p><p>المزامنة: ${syncText()}</p><div class="btns" style="margin-top:8px">${btn('sync', icon('sync') + ' زامن الآن')}${st.has_users ? btn('logout', 'خروج', 'light') : ''}</div></div>${aboutHtml()}`;
    }
    if (tab === 'shop') {
      const row = (act, t, sub, end) => it({ act }, t, sub, end), view = { nodebt: 'بلا ديون', stock: 'المواد فقط' }[st.staff_view];
      return `<div class="list">
        ${row('shop-set', 'بيانات المحل', dots(esc(st.shop_name), esc(st.phone), esc(st.address)))}
        ${row('logo-set', 'شعار المحل على الفواتير', st.logo ? 'مُضاف' : 'بلا شعار', st.logo ? `<img src="${esc(st.logo)}" alt="" style="max-height:36px">` : '')}
        ${it({ act: 'go', page: 'money', tab: 'cur' }, 'العملات', `أسعارها، وعملتك الأساسية (${esc(curName(base()))})، وعملة الفواتير`, curs().map((c) => esc(c.symbol)).join('، '))}
        ${row('rate', 'سعر الدولار', 'تكتبه بنفسك', `<b>${fmtNum(st.rate / 100, 2)}</b> ل.س`)}
        ${row('tax-set', 'الضريبة', st.tax_pct ? `${esc(st.tax_pct)}% على المبيعات` : 'بلا ضريبة')}
        ${row('lock-set', 'إقفال الفترة', st.lock ? `لا تعديل حتى ${dateStr(st.lock)}` : 'لا فترة مقفلة')}
        ${row('remind-set', 'تذكير المتأخرين بواتساب', st.remind_on ? `كل يوم الساعة ${esc(st.remind_time || '10:00')} لمن تأخر ${esc(st.remind_days || 30)} يوماً` : 'متوقف')}
        ${row('view-set', 'ما يراه الموظف', view || 'كل شيء عدا التكلفة والأرباح')}
        ${row('pin-set', 'رمز دخول صاحب المحل', st.owner_pin ? 'مُفعّل على هذا الجهاز' : 'لا رمز: من يفتح البرنامج يرى كل شيء')}</div>
        ${!isMobile() && T ? `<label class="check"><input type="checkbox" data-change="silent-set" ${store.get('silent80', false) ? 'checked' : ''}><span>اطبع إيصال 80 مم مباشرة<small>على طابعة ويندوز الافتراضية، بلا نافذة طباعة.</small></span></label>` : ''}${aboutHtml()}`;
    }
    if (tab === 'devices') {
      const list = await call('devices');
      return `<p class="muted small" style="margin-bottom:8px">تتزامن الأجهزة وهي على شبكة الواي فاي نفسها، بلا إنترنت. جهاز المدير هو المرجع.</p>
        <div class="bar">${btn('pair', icon('plus') + ' ربط جهاز موظف')}${btn('sync', icon('sync') + ' زامن الآن', 'light')}${btn('name-set', 'اسم هذا الجهاز: ' + esc(st.device_name), 'light')}</div>
        ${listOf(list, (d) => `<div class="it"><span class="grow"><span class="name">${esc(d.name)}</span><small>${d.last_seen ? 'آخر اتصال ' + when(d.last_seen) : 'لم يتصل بعد'}</small></span>${d.revoked ? '<span class="tag red">موقوف</span>' : btn('device-off', 'إيقاف', 'small danger', { id: d.id, name: d.name })}</div>`, 'لا أجهزة موظفين بعد')}`;
    }
    const b = st.daily_backup;
    return `<p class="muted small" style="margin-bottom:8px">بياناتك على هذا الجهاز وحده. احفظ نسخة خارجه (هاتف آخر أو ذاكرة USB)، فإن ضاع أو تعطّل ترجع كلها على جهاز جديد.</p>
      <div class="card"><h2>نسخة في ملف</h2><p>${st.last_backup ? `آخر ملف حُفظ: <b>${when(st.last_backup)}</b>` : 'لم تحفظ ملفاً بعد'}</p>${b.dir ? `<p class="muted small">ونسخة يومية وحدها في <span dir="ltr">${esc(b.dir)}</span>${b.at ? `، آخرها ${when(b.at)}` : ''}</p>${b.error ? `<div class="note bad">${esc(b.error)}</div>` : ''}` : ''}
        <div class="btns" style="margin-top:8px">${btn('backup-file', icon('file') + ' احفظ نسخة في ملف')}${b.dir ? btn('local-backup', 'نسخة الآن في المجلد', 'light') : ''}${btn('restore-file', 'استعادة من ملف', 'light')}</div></div>
      <div class="card"><h2>بيانات تجريبية</h2>${st.demo != null ? `<p>أنت الآن في بيانات تجريبية. رمزا الموظفين فيها 1111 و2222.</p><div class="btns" style="margin-top:8px">${btn('demo-clear', 'امسحها وابدأ بمحلي', 'danger')}</div>` : `<p class="muted small">محل كامل بمواد وفواتير وديون لتجرّب البرنامج. تُحمَّل فقط قبل أن تسجّل شيئاً، وتُمسح بضغطة.</p><div class="btns" style="margin-top:8px">${btn('demo-load', 'حمّل بيانات تجريبية', 'light')}</div>`}</div>`;
  },
};
const syncText = () => { const s = S.st; return s.syncing ? 'جارية…' : s.sync_error ? `<span class="red">${esc(s.sync_error)}</span>` : s.last_sync ? 'آخر مزامنة ' + when(s.last_sync) : 'لم تبدأ بعد'; };
/** المظهر لهذا الجهاز وحده */
actions['theme-set'] = (el, d) => { theme(d.k); return render(); };
const themeHtml = () => { const v = store.get('theme', 'auto'); return `<div class="list" style="margin-top:14px"><div class="it"><span class="grow"><span class="name">مظهر البرنامج</span><small>على هذا الجهاز فقط</small></span><div class="seg" data-glide="theme" role="group" aria-label="المظهر">${[['auto', 'تلقائي'], ['light', 'فاتح'], ['dark', 'داكن']].map(([k, t]) => `<button type="button" class="${v === k ? 'on' : ''}" aria-pressed="${v === k}" data-act="theme-set" data-k="${k}">${t}</button>`).join('')}</div></div></div>`; };
const aboutHtml = () => `${themeHtml()}<div class="btns" style="margin-top:14px">${btn('guide', 'طريقة الاستعمال', 'light')}${btn('news', 'الجديد في الإصدار ' + esc(S.st.version), 'light')}</div>`;

// ---------- المحل ----------
const saveSet = async (v, l) => { S.st = await call('settings', Object.assign({ day_start: dayStart() }, v)); await done('حُفظ ✓', l); };
actions['shop-set'] = () => form({ title: 'بيانات المحل', fields: [{ id: 'shop_name', label: 'اسم المحل', value: S.st.shop_name }, { id: 'phone', label: 'الهاتف', t: 'tel', value: S.st.phone, half: true }, { id: 'address', label: 'العنوان', value: S.st.address, half: true }, { id: 'footer', label: 'سطر أسفل الفاتورة', value: S.st.footer, ph: 'شكراً لزيارتكم' }], save: saveSet });
actions['tax-set'] = () => form({ title: 'الضريبة', top: '<p class="muted small">تُضاف إلى كل فاتورة بيع وتُسجَّل في حساب مستقل. اتركها فارغة إن لم تكن تحتاجها.</p>', fields: [{ id: 'tax_pct', label: 'النسبة %', t: 'amount', value: S.st.tax_pct, half: true }, { id: 'tax_no', label: 'الرقم الضريبي', value: S.st.tax_no, half: true }], save: saveSet });
actions['lock-set'] = () => form({ title: 'إقفال الفترة', top: '<p class="muted small">لا يُسجَّل ولا يُعدَّل ولا يُلغى شيء بتاريخ هذا اليوم أو قبله. امسح التاريخ لفتحها.</p>', fields: [{ id: 'lock', label: 'مقفل حتى', t: 'date', value: S.st.lock }], save: saveSet });
actions['view-set'] = () => form({ title: 'ما يراه الموظف', fields: [{ id: 'staff_view', label: 'على أجهزة الموظفين وعند دخولهم برمزهم', t: 'select', value: S.st.staff_view || 'full', list: [{ id: 'full', name: 'كل شيء عدا التكلفة والأرباح' }, { id: 'nodebt', name: 'بلا ديون الزبائن والأقساط' }, { id: 'stock', name: 'المواد وأسعارها فقط' }] }], save: saveSet });
actions['name-set'] = () => form({ title: 'اسم هذا الجهاز', fields: [{ id: 'name', label: 'يظهر على ما تسجّله منه', value: S.st.device_name }], save: saveSet });
actions['pin-set'] = () => form({ title: 'رمز صاحب المحل', top: '<p class="muted small">يُطلب عند فتح البرنامج على هذا الجهاز وحده. إن نسيته لا يفتح البرنامج إلا باستعادة نسخة احتياطية على جهاز آخر، فاكتبه عندك.</p>', fields: [{ id: 'owner_pin', label: 'رمز جديد (4 أرقام أو أكثر)', t: 'pin', half: true }, { id: 'again', label: 'أعد كتابته', t: 'pin', half: true }], buttons: S.st.owner_pin ? btn('pin-off', 'إلغاء الرمز', 'danger') : '', save: async (v, l) => { if (!v.owner_pin) throw new Error('اكتب الرمز'); if (v.owner_pin !== v.again) throw new Error('الرمزان مختلفان'); await saveSet({ owner_pin: v.owner_pin }, l); } });
actions['pin-off'] = async () => { if (await ask('إلغاء رمز الدخول؟ من يفتح البرنامج على هذا الجهاز يرى كل شيء.', 'ألغِ الرمز')) await saveSet({ owner_pin: '' }); };
actions['remind-set'] = () => form({ title: 'تذكير المتأخرين بواتساب', top: '<p class="muted small">في الموعد يعرض عليك البرنامج من تأخر، ويفتح لك واتساب برسالة جاهزة لكل زبون لترسلها. لا يرسل شيئاً وحده.</p>', fields: [{ id: 'remind_on', label: 'ذكّرني كل يوم', t: 'check', value: S.st.remind_on }, { id: 'remind_time', label: 'الساعة', t: 'time', value: S.st.remind_time || '10:00', half: true }, { id: 'remind_days', label: 'من تأخر أكثر من (يوم)', t: 'int', value: S.st.remind_days || '30', half: true }, { id: 'remind_text', label: 'نص الرسالة', t: 'area', value: S.st.remind_text || REMIND_TEXT, hint: 'يُستبدل: {الاسم} {المبلغ} {السبب} {المتجر}' }], save: saveSet });
actions['silent-set'] = (el) => store.set('silent80', el.checked);

/** الشعار يُصغَّر هنا: يدخل في كل فاتورة وفي المزامنة */
actions['logo-set'] = () => sheet('شعار المحل', `${S.st.logo ? `<p style="text-align:center"><img src="${esc(S.st.logo)}" alt="الشعار الحالي" style="max-width:220px"></p>` : '<p class="muted">يظهر أعلى الفواتير والسندات.</p>'}<div class="btns">${btn('logo-pick', 'اختر صورة')}${S.st.logo ? btn('logo-off', 'إزالة الشعار', 'danger') : ''}</div>`);
actions['logo-off'] = () => saveSet({ logo: '' });
actions['logo-pick'] = async () => {
  const data = await openFile();
  if (!data) return;
  const type = data.slice(0, 5) === 'iVBOR' ? 'png' : data.slice(0, 4) === '/9j/' ? 'jpeg' : data.slice(0, 5) === 'UklGR' ? 'webp' : '';
  if (!type) throw new Error('اختر صورة PNG أو JPG');
  const img = new Image();
  await new Promise((ok, no) => { img.onload = ok; img.onerror = () => no(new Error('تعذّرت قراءة الصورة')); img.src = `data:image/${type};base64,${data}`; });
  const k = Math.min(1, 220 / Math.max(img.width, img.height)), c = document.createElement('canvas');
  c.width = Math.round(img.width * k); c.height = Math.round(img.height * k);
  c.getContext('2d').drawImage(img, 0, 0, c.width, c.height);
  await saveSet({ logo: c.toDataURL('image/png') });
};

// ---------- النسخ الاحتياطي ----------
const restored = async () => { closeAll(); newUser(); await loadStatus(); await boot(); toast('رجعت البيانات ✓'); };
const sureRestore = (what) => !S.st.setup || ask(`استعادة ${what}؟ تحلّ محل كل البيانات الموجودة على هذا الجهاز الآن.`, 'استعد');
actions['restore-file'] = async () => { const data = await openFile(); if (!data || !await sureRestore('هذا الملف')) return; await call('backup_import', { data }); await restored(); };
// نوع معروف كـ gzip يجعل أندرويد يضيف .gz إلى اسم الملف
actions['backup-file'] = async () => { const r = await call('backup_export'); if (await saveFile(r.name, r.data, 'application/octet-stream', 'mhb')) { await call('backup_done'); await done('حُفظت النسخة ✓', null); } };
actions['local-backup'] = async () => { await call('local_backup'); await done('حُفظت النسخة ✓', null); };
actions['demo-load'] = async () => { toast('جارٍ التحميل…'); await call('demo_load'); closeAll(); S.page = 'home'; await done('حُمّلت البيانات التجريبية ✓', null); };
actions['demo-clear'] = async () => { if (!await ask(`مسح البيانات التجريبية والبدء من جديد؟${S.st.demo > 0 ? ` سجّلتَ بعدها ${S.st.demo} عملية، وستُمسح أيضاً.` : ''}`, 'امسح')) return; await call('demo_clear'); store.set('cart', null); await restored(); };

// ---------- الأجهزة ----------
actions['pair-share'] = (el, d) => shareText('رمز ربط محاسب: ' + d.text);
actions.pair = async () => {
  const p = await call('pair_code');
  const l = sheet('ربط جهاز موظف', `<ol style="padding-right:20px"><li>على هاتف الموظف: افتح محاسب واختر «هذا جهاز موظف».</li><li>امسح هذا الرمز، أو انسخه إليه.</li></ol><div class="qr">${p.svg}</div><div class="btns">${btn('copy', 'نسخ الرمز', 'light', { text: p.code })}${btn('pair-share', icon('share') + ' إرسال', 'light', { text: p.code })}</div><p class="muted small">يصلح لجهاز واحد وتنتهي صلاحيته ${when(p.expires)}. يجب أن يكون الجهازان على شبكة الواي فاي نفسها. عنوان هذا الجهاز عليها: <span dir="ltr">${esc(p.addr)}</span></p>`);
  const n = (await call('devices')).length;
  const look = async () => { if (!l.isConnected) return; try { if ((await call('devices')).length > n) return await done('رُبط الجهاز ✓', l); } catch (e) { /* يُعاد */ } setTimeout(look, 2500); };
  setTimeout(look, 2500);
};
actions['device-off'] = async (el, d) => { if (!await ask(`إيقاف جهاز «${d.name}»؟ لن يستطيع رؤية بيانات جديدة ولا تسجيل شيء. ما سجّله قبلاً يبقى.`, 'أوقفه')) return; await call('device_revoke', { id: d.id }); await done('أُوقف الجهاز', null); };

// ---------- طريقة الاستعمال ----------
const GUIDE = [
  ['البداية', ['اكتب بيانات المحل من «الإعدادات»، وراجع العملات وأسعارها من «الصندوق ← العملات».', 'أضف المواد من «المواد»: السعر والكمية وتكلفتها عليك. عندك قائمة جاهزة؟ «إكسل: استيراد وتصدير».', 'الديون القديمة: افتح الزبون أو المورد واضغط «رصيد سابق».', 'احفظ نسخة في ملف من «الإعدادات ← النسخ الاحتياطي»، وكرّرها كل أسبوع.']],
  ['البيع', ['من «نقطة البيع» اضغط المادة أو امسح الباركود. العبوة والميزان يُعرفان من الباركود.', 'عملة الفاتورة تختارها بجانب اسم الزبون، ويحوّل البرنامج كل الأسعار إليها.', 'اختر الزبون للبيع بالدين، أو اكتب ما دفعه بأي عملة. الباقي يُحسب وحده.', '«علّق الفاتورة» لتخدم زبوناً آخر ثم ترجع إليها.', 'بعد الحفظ: اطبع A4 أو 80 مم، أو أرسلها بواتساب.']],
  ['الشراء والمرتجع وعرض السعر', ['من نقطة البيع نفسها: بدّل النوع من الأعلى.', 'مرتجع فاتورة معروفة: افتحها من «سجل الفواتير» واضغط «مرتجع».', 'عرض السعر والطلبية لا يغيّران المخزون. يتحولان إلى فاتورة بضغطة.']],
  ['الديون والأقساط والشيكات', ['«الزبائن»: الرصيد وكشف الحساب والأقساط لكل واحد.', 'التقسيط من الفاتورة مباشرة، أو من صفحة الزبون.', 'دين يتغير مع سعر الدولار أم ثابت؟ من صفحة الزبون «دينه مقابل الدولار ← تغيير»، أو لدين واحد عند تسجيله.', 'الشيكات من «الصندوق ← الشيكات»: تحصيل أو تظهير أو إرجاع.']],
  ['الصندوق والعملات', ['قبض، دفع، مصروف، إيراد، تصريف عملة، نقل بين الصناديق: كلها من «الصندوق».', 'وضعتَ نقداً من جيبك أو أخذت منه: «رصيد» و«سحب» على الصندوق نفسه، ولا يدخلان في الربح.', 'لكل عملة خيار: مربوطة بسعر السوق وتتجدد وحدها، أو بسعر ثابت تكتبه أنت.', 'افتح الصندوق لتختار قيمته بالعملات الأخرى: تتغير مع سعر الدولار، أو ثابتة بسعر يوم التسجيل.', 'الوردية: افتحها بما في الدرج، وعند إغلاقها يقول لك البرنامج إن كان ناقصاً أو زائداً.']],
  ['المستودعات', ['الجرد: اكتب ما عددته فقط، ويُصحَّح الباقي.', 'الملصقات، والمناقلة بين المستودعات، والتصنيع من وصفة: كل منها في تبويبه.']],
  ['الموظفون وأجهزتهم', ['أضف الموظف وحدّد صلاحياته ورمز دخوله.', 'لربط هاتفه: «الإعدادات ← الأجهزة ← ربط جهاز موظف». تعمل المزامنة حين يكون الجهازان على شبكة الواي فاي نفسها، بلا إنترنت ولا حساب.', 'عمليات الموظف تصل حين يكون محاسب مفتوحاً على جهاز المدير، وإلا تنتظر وتصل عند فتحه.', 'حدّث كل الأجهزة إلى الإصدار نفسه.', 'على ويندوز: إن سأل جدار الحماية عند أول تشغيل، اختر «السماح».']],
  ['إن ضاع الجهاز', ['ثبّت محاسب على جهاز جديد واختر «استعادة من ملف».', 'يكمل الموظفون معه بلا ربط جديد. لا تفتح محاسب على الجهاز القديم بعدها.']],
  ['الأخطاء', ['لا يُحذف شيء: ألغِ العملية من مكانها أو من «سجل العمليات»، فيرجع المخزون والحسابات كما كانا.']],
];
actions.guide = () => sheet('طريقة الاستعمال', `<div class="guide">${GUIDE.map(([t, l]) => `<h3>${t}</h3><ul>${l.map((x) => `<li>${x}</li>`).join('')}</ul>`).join('')}</div>${isMobile() ? '' : '<h3 class="sec">اختصارات لوحة المفاتيح</h3><p>F2 بحث المواد، F4 نقدي أو دين، F8 تعليق، F9 حفظ الفاتورة، F10 الحاسبة، Esc إغلاق.</p>'}`, { wide: true });
