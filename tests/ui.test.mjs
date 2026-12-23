// اختبار الواجهة كاملة في متصفح حقيقي مع نواة Rust الحقيقية:
// جهاز مدير + جهاز موظف يدخل برمزه + استعادة نسخة من ملف على جهاز ثالث.
// أسعار العملات هنا من خادم صغير في هذا الملف، فلا يتصل الاختبار بالإنترنت.
// التشغيل: npm run test:ui   (يبني devserver ثم يشغّل Chromium عبر Playwright)
import { createRequire } from 'node:module';
import { spawn, execSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { createServer } from 'node:http';
import path from 'node:path';
import assert from 'node:assert/strict';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const shots = process.env.SHOTS_DIR || path.join(tmpdir(), 'mohasib-shots');
mkdirSync(shots, { recursive: true });

// متصفح النظام في هواتف 2018 لا يفهم ما هو أحدث من ذلك، فتبقى الشاشة بيضاء
for (const f of readdirSync(path.join(root, 'ui')).filter((n) => n.endsWith('.js'))) assert.doesNotMatch(readFileSync(path.join(root, 'ui', f), 'utf8'), /\?\?|\?\.\D|(\|\||&&)=|\.(flat|flatMap|replaceAll|matchAll|at)\(|fromEntries|structuredClone/, f + ': صياغة لا تفهمها الهواتف القديمة في ui/app.js');

execSync('cargo build -q -p mohasib-core --bin devserver', { cwd: root, stdio: 'inherit' });
const bin = path.join(root, 'target', 'debug', 'devserver');
const procs = [];
const fx = createServer((_, res) => res.end(JSON.stringify({ usd: { try: 43, eur: 0.85, sar: 3.75, jpy: 156.2, syp: 11000, btc: 0.00001 } })));
await new Promise((r) => fx.listen(0, '127.0.0.1', r));
function server(port, syncPort) {
  const dir = mkdtempSync(path.join(tmpdir(), 'mohasib-ui-'));
  const env = { ...process.env, MOHASIB_FX_URL: `http://127.0.0.1:${fx.address().port}/` };
  const p = spawn(bin, ['--dir', dir, '--port', String(port), '--ui', path.join(root, 'ui'), '--sync-port', String(syncPort)], { stdio: ['ignore', 'pipe', 'inherit'], env });
  procs.push(p);
  return new Promise((res) => p.stdout.once('data', () => res(`http://127.0.0.1:${port}`)));
}

const errors = [];
const browser = await chromium.launch(process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {});
const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, acceptDownloads: true, reducedMotion: 'reduce' });
async function page(url) {
  const p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  p.on('pageerror', (e) => errors.push(e.message));
  // رفض الأوامر الخاطئة يعود من خادم التجربة برمز 400، وهذا متوقع
  p.on('console', (m) => { if (m.type() === 'error' && !/status of 400/.test(m.text())) errors.push(m.text()); });
  await p.goto(url);
  return p;
}
const shot = (p, name) => p.screenshot({ path: path.join(shots, name + '.png') });
/** ينتظر الرسالة ثم يمحوها، فلا تُحسب للخطوة التالية */
const toast = async (p, text) => { await p.locator('#toast', { hasText: text }).waitFor(); await p.evaluate(() => { const t = $('#toast'); t.textContent = ''; t.hidden = true; }); };
const top = (p) => p.locator('#sheets > .sheet:last-child');
/** زر بأمره (data-act) في النافذة العليا، أو في الصفحة إن لم تُفتح نافذة */
const act = async (p, name, text) => {
  const at = (await p.locator('#sheets > .sheet').count()) ? top(p) : p.locator('body');
  await at.locator(`[data-act="${name}"]`, text ? { hasText: text } : {}).first().click();
};
const go = async (p, page, tab) => { await p.evaluate(([a, b]) => go(a, b), [page, tab]); };
const see = (p, text) => top(p).getByText(text).first().waitFor();
/** إيصال السند يُفتح بعد رسالة الحفظ بلحظة */
const receipt = (p) => top(p).locator('[data-paper]').waitFor();
const shut = async (p) => { await p.evaluate(() => closeAll()); };
/** يملأ حقول النموذج المفتوح ويحفظه. warn: سؤال ينتظره بعد الحفظ ويتابع */
async function fill(p, values, msg, warn) {
  await top(p).locator('form').waitFor();
  for (const [k, v] of Object.entries(values)) {
    const f = top(p).locator('#f-' + k);
    if (typeof v === 'boolean') await f.setChecked(v); else if (await f.evaluate((e) => e.tagName) === 'SELECT') await f.selectOption(v); else await f.fill(v);
  }
  await top(p).locator('form [type=submit]').click();
  if (warn) { await see(p, warn); await act(p, 'ask-ok'); }
  if (msg) await toast(p, msg);
}
const good = (p, name) => p.locator('#goods .good', { hasText: name });
/** يضيف إلى الفاتورة ثم يفتحها (على الهاتف تُغطي المواد) */
async function cart(p, names) {
  await p.evaluate(() => document.body.classList.remove('show-cart'));
  for (const n of names) { await good(p, n).click(); await p.locator('#cart .cl', { hasText: n }).waitFor({ state: 'attached' }); }
  await p.locator('.pos-go').click();
}
async function save(p, title) {
  await p.locator('[data-act=cart-save]').click();
  await toast(p, 'حُفظت');
  await see(p, title);
}
async function pin(p, who, code) {
  await p.locator('[data-act=login-who]', { hasText: who }).click();
  for (const d of code) await p.locator('#full [data-act=pin]', { hasText: d }).click();
  await p.locator('#full [data-act=pin]', { hasText: 'دخول' }).click();
}

try {
  const [mUrl, eUrl, rUrl] = await Promise.all([server(8091, 48900), server(8092, 48950), server(8093, 48960)]);

  // ===== جهاز المدير =====
  const m = await page(mUrl);
  await m.getByText('هذا جهاز المدير').click();
  await shot(m, '01-setup');
  await m.fill('#f-shop', 'محل الأمل');
  await m.fill('#f-me', 'أبو أحمد');
  await m.locator('#setup-form [type=submit]').click();
  await top(m).waitFor();
  await shut(m);

  // المواد بكمياتها وتكلفتها
  await go(m, 'stock');
  for (const [name, price, cur, qty, cost] of [['سكر', '١٢٥٠٠', 'SYP', '10', '10000'], ['زيت', '3.5', 'USD', '5', '2.5'], ['رز', '9000', 'SYP', '', '']]) {
    await act(m, 'item-form');
    await fill(m, { name, price, cur, qty, cost, barcode: name === 'سكر' ? '6210001000013' : '' }, 'حُفظت المادة');
  }
  await m.locator('#list .it', { hasText: 'رز' }).locator('.red').first().waitFor(); // كمية صفر بالأحمر
  await shot(m, '02-items');

  // بيانات المحل، وسعر الدولار
  await go(m, 'settings', 'shop');
  await act(m, 'shop-set');
  await fill(m, { phone: '0944000111', address: 'دمشق - الميدان' }, 'حُفظ');
  await act(m, 'rate');
  await fill(m, { rate: '13000' }, 'حُفظ السعر');
  await m.locator('#topbar .rate', { hasText: '13,000' }).waitFor();
  await shot(m, '03-settings');

  // فاتورة شراء من مورد جديد على الحساب
  await go(m, 'sell');
  await m.locator('.pos-go').click();
  await m.locator('[data-input=cart-mode]').selectOption('purchase');
  await cart(m, ['رز']);
  await m.locator('#cart [data-k=qty]').fill('20');
  await m.locator('#cart [data-k=price]').fill('7000');
  await m.locator('#cart .tot.big', { hasText: '140,000 ل.س' }).waitFor();
  await m.locator('[data-act=cart-debt][data-v="1"]').click();
  await act(m, 'pick-new');
  await fill(m, { name: 'شركة الرز' });
  await m.locator('#cart .pickbtn', { hasText: 'شركة الرز' }).waitFor();
  await shot(m, '04-purchase');
  await save(m, 'فاتورة شراء رقم 1');
  await shut(m);

  // بيع نقدي: تظهر الفاتورة برقمها، وتُحفظ صورة وPDF
  await m.locator('.pos-go').click();
  await m.locator('[data-input=cart-mode]').selectOption('sale');
  await cart(m, ['سكر', 'سكر']);
  await m.waitForFunction(() => $('#cart [data-k=qty]').value === '2');
  await m.locator('#cart .tot.big', { hasText: '25,000 ل.س' }).waitFor();
  await save(m, 'فاتورة بيع رقم 1');
  await see(m, '0944000111');
  await shot(m, '05-invoice');
  assert.ok(await m.evaluate(() => { const b = layer().querySelector('[data-paper]'); return b.firstElementChild.getBoundingClientRect().width <= b.clientWidth; }), 'الفاتورة أعرض من الشاشة');
  for (const [k, magic] of [['png', '\x89PNG'], ['pdf', '%PDF']]) {
    const down = m.waitForEvent('download');
    await top(m).locator(`[data-act=paper-file][data-k=${k}]`).click();
    const f = await down;
    assert.equal(f.suggestedFilename(), 'invoice-1.' + k);
    assert.equal(readFileSync(await f.path()).toString('latin1').slice(0, 4), magic);
  }
  await shut(m);
  await good(m, 'سكر').getByText('8').waitFor();

  // بيع على الحساب بعملتين لزبون جديد
  await cart(m, ['زيت', 'سكر']);
  await m.locator('#cart .tot.big', { hasText: '$3.5' }).waitFor();
  await m.locator('#cart .tot', { hasText: '58,000 ل.س' }).waitFor(); // 12,500 + 3.5×13,000
  await m.locator('[data-act=cart-debt][data-v="1"]').click();
  await act(m, 'pick-new');
  await fill(m, { name: 'خالد', phone: '0933123456' });
  await m.locator('#cart .pickbtn', { hasText: 'خالد' }).waitFor();
  await shot(m, '06-cart');
  await save(m, 'فاتورة بيع رقم 2');
  await shut(m);

  // قبض دفعة
  await go(m, 'parties', 'customer');
  await m.locator('#list .it', { hasText: 'خالد' }).click();
  await act(m, 'money-form', 'قبض منه');
  await fill(m, { amount: '٢٥٠٠' }, 'حُفظ');
  await see(m, 'سند قبض');
  await m.locator('#sheets > .sheet:last-child .x').click();
  await see(m, '10,000 ل.س');
  await see(m, '$3.5');
  await shot(m, '07-customer');
  await shut(m);

  // خطأ واضح بالعربية، والنافذة تبقى بما كُتب فيها
  await act(m, 'party-form');
  await fill(m, { note: 'بلا اسم' }, 'الاسم مطلوب');
  assert.equal(await m.locator('#f-note').inputValue(), 'بلا اسم');
  await shut(m);

  // مصروف أمبيرات
  await go(m, 'money');
  await m.evaluate(() => moneyForm('expense'));
  await fill(m, { account: '5104', amount: '5000', note: 'أمبيرات' }, 'حُفظ');
  await receipt(m);
  await shut(m);

  // مرتجع: قطعة سكر من الفاتورة 1
  await go(m, 'docs');
  await m.locator('#list .it', { hasText: 'بيع 1 ' }).click();
  await act(m, 'doc-return');
  await fill(m, { q0: '1' }, 'حُفظ المرتجع');
  await see(m, 'مرتجع بيع');
  await shut(m);

  // عرض سعر يصير فاتورة، ثم تُلغى الفاتورة
  await act(m, 'tab', 'عروض');
  await act(m, 'sell-new', 'عرض سعر');
  await cart(m, ['زيت']);
  await save(m, 'عرض سعر رقم 1');
  await act(m, 'doc-convert');
  await m.locator('#cart .note', { hasText: 'تحويل عرض سعر' }).waitFor();
  await save(m, 'فاتورة بيع رقم 3');
  await act(m, 'void');
  await act(m, 'ask-ok');
  await toast(m, 'أُلغيت');
  await shut(m);

  // التقارير: الأرباح والميزان
  // مبيعات 37,500 − مرتجع 12,500 = 25,000؛ التكلفة 30,000 − 10,000 = 20,000؛ أمبيرات 5,000 → ربح الليرة 0، والدولار 3.5 − 2.5 = $1
  const inc = (await m.evaluate(() => call('report', { name: 'income' }))).report;
  assert.deepEqual(inc.net, { USD: 100 });
  await go(m, 'reports');
  for (const name of await m.evaluate(() => Object.keys(REPORTS))) {
    await m.evaluate((n) => actions.report(null, { name: n }), name);
    await m.locator('#list table').first().waitFor();
    if (name === 'trial' || name === 'balance') await m.locator('#list').getByText(/متوازن/).first().waitFor();
    if (name === 'income') await shot(m, '08-income');
    assert.doesNotMatch(await m.locator('#view').innerText(), /undefined|NaN|\[object/, name);
  }

  // ===== الموظف: صلاحياته ورمزه، على جهاز المدير نفسه =====
  await go(m, 'staff', 'list');
  await act(m, 'staff-form');
  await fill(m, { name: 'سامر', salary: '600000', pin: '2222', p_return: true }, 'حُفظ');
  await m.locator('#view .it', { hasText: 'سامر' }).click();
  await act(m, 'advance-form');
  await fill(m, { amount: '100000' }, 'سُجّلت السلفة', 'سيصبح الصندوق سالباً');
  await act(m, 'salary-form');
  assert.equal(await m.inputValue('#f-deduct'), '100000');
  await fill(m, {}, 'صُرف الراتب', 'سيصبح الصندوق سالباً');
  await shut(m);
  await go(m, 'settings', 'shop');
  await act(m, 'pin-set');
  await fill(m, { owner_pin: '9999', again: '9999' }, 'حُفظ');
  await m.evaluate(() => actions.logout());
  await shot(m, '09-login');
  await pin(m, 'سامر', '1234');
  await toast(m, 'الرمز');
  await pin(m, 'سامر', '2222');
  await m.locator('#app').waitFor();
  assert.deepEqual(await m.evaluate(() => NAV.filter(visible).filter((k) => ['staff', 'books'].includes(k))), []);
  await go(m, 'reports'); // بلا صلاحية التقارير: حركة يومه هو فقط
  assert.deepEqual(await m.locator('#view [data-act=report]').evaluateAll((l) => l.map((b) => b.dataset.name)), ['daily']);
  await assert.rejects(m.evaluate(() => call('report', { name: 'income' })), /صلاحية|المدير/);
  assert.equal(await m.evaluate(async () => (await call('items', { q: 'سكر' }))[0].cost), undefined, 'الموظف يرى التكلفة');
  await m.evaluate(() => actions.logout());
  await pin(m, 'أبو أحمد', '9999');
  await m.locator('#app').waitFor();
  await m.evaluate(() => saveSet({ owner_pin: '' }));

  // ===== جهاز الموظف: بلا أي حساب، يكتب الرمز ثم يدخل =====
  await go(m, 'settings', 'devices');
  await act(m, 'pair');
  await m.locator('.qr svg').waitFor();
  const code = (await top(m).locator('[data-act=copy]').getAttribute('data-text')).trim();
  assert.match(code, /^MH/);
  await shot(m, '10-pair');
  await shut(m);
  const e = await page(eUrl);
  await e.getByText('هذا جهاز موظف').click();
  await e.fill('#f-me', 'هاتف المحل');
  await e.fill('#f-code', code);
  await e.locator('#setup-form [type=submit]').click();
  await toast(e, 'تم الربط');
  await shut(e);
  // بلا دخول يبيع باسم الجهاز بأقل الصلاحيات. يدخل سامر برمزه من القائمة
  await e.locator('#tabs [data-act=menu]').click();
  await act(e, 'login-open');
  await pin(e, 'سامر', '2222');
  await e.locator('#side .who strong', { hasText: 'سامر' }).waitFor({ state: 'attached' });
  await go(e, 'sell');
  await good(e, 'زيت').waitFor();
  // يبيع لخالد على الحساب، ولا يعدّل السعر ولا يخصم
  await cart(e, ['زيت']);
  assert.equal(await e.locator('#cart [data-k=price]').getAttribute('readonly'), '');
  await e.locator('[data-act=cart-more]').click();
  assert.equal(await e.locator('#cart [data-k=disc]').count(), 0);
  await e.locator('[data-act=cart-debt][data-v="1"]').click();
  await top(e).locator('.it', { hasText: 'خالد' }).click();
  await e.locator('#cart .pickbtn', { hasText: 'خالد' }).waitFor();
  await save(e, 'فاتورة بيع');
  assert.equal(await top(e).getByText('ربح هذه الفاتورة').count(), 0);
  await shot(e, '11-employee');
  await shut(e);
  await e.evaluate(() => actions.sync());
  await e.locator('#syncb .pill.ok').waitFor();

  // عنوان كل صفحة كامل على أضيق الهواتف، ومعه أعرض ما يظهر في الشريط: سعر بكسور، وتنبيه النسخ للمدير، وانقطاع الاتصال للموظف
  for (const p of [m, e]) {
    const cut = [];
    for (const width of [320, 360, 412]) {
      await p.setViewportSize({ width, height: 700 });
      cut.push(...await p.evaluate((w) => {
        const old = syncBadge, rate = S.st.rate;
        syncBadge = () => `<button type="button" class="pill warn">${icon(mgr() ? 'file' : 'sync')}<span class="${mgr() ? 'wide-only' : ''}">غير متصل · 12</span></button>`;
        S.st.rate = 1325050;
        const bad = Object.keys(PAGES).filter(visible).filter((k) => { S.page = k; shell(); const h = document.querySelector('#topbar h1'); return h.scrollWidth > h.clientWidth || document.body.scrollWidth > w; }).map((k) => `${w}: ${PAGES[k].short}`);
        syncBadge = old; S.st.rate = rate;
        return bad;
      }, width));
      await go(p, 'home');
      await shot(p, `width-${width}-${p === m ? 'manager' : 'employee'}`);
    }
    assert.deepEqual(cut, [], 'عنوان مقطوع');
    await p.setViewportSize({ width: 390, height: 844 });
  }

  // المدير يرى بيع الموظف ويراجعه ثم يلغيه
  await go(m, 'staff', 'review');
  await m.locator('#view .it', { hasText: 'سامر' }).first().waitFor();
  await shot(m, '12-review');
  await act(m, 'review-all');
  await m.getByText('لا شيء ينتظر المراجعة').waitFor();
  const khaled = async (text) => { await go(m, 'parties', 'customer'); await m.locator('#list .it', { hasText: 'خالد' }).getByText(text).waitFor(); };
  await khaled('$7');
  await go(m, 'staff', 'audit');
  await m.locator('#list .it', { hasText: 'سامر' }).filter({ hasText: 'بيع' }).first().locator('[data-act=void]').click();
  await act(m, 'ask-ok');
  await toast(m, 'أُلغيت');
  await khaled('$3.5');

  // ===== بقية الأقسام: أصل وإهلاكه، مستودع ومناقلة، تصريف، قيد، تقسيط =====
  await go(m, 'books');
  await m.evaluate(() => actions['asset-form'](null, {}));
  await fill(m, { name: 'براد عرض', cur: 'USD', cost: '600', life_months: '60' }, 'حُفظ', 'سيصبح الصندوق سالباً');
  await m.evaluate(() => actions.depreciate());
  await fill(m, {}, '✓');
  assert.equal((await m.evaluate(() => call('assets')))[0].name, 'براد عرض');
  await m.evaluate(() => actions['journal-form']());
  const jr = top(m).locator('[data-jrow]');
  for (const [i, acc, side] of [[0, '1101', 'debit'], [1, '3101', 'credit']]) {
    await jr.nth(i).locator('select').first().selectOption(acc);
    await jr.nth(i).locator(`[data-k=${side}]`).fill('1000000');
  }
  await top(m).locator('#f-memo').fill('رأس مال إضافي');
  await top(m).locator('form [type=submit]').click();
  await toast(m, 'حُفظ القيد');
  await m.evaluate(() => moneyForm('exchange'));
  await fill(m, { from_amount: '10', to_amount: '130000' }, 'حُفظ', 'سيصبح الصندوق سالباً');
  await receipt(m);
  await shut(m);
  await m.evaluate(() => actions['wh-form'](null, {}));
  await fill(m, { name: 'المخزن الخلفي' }, 'حُفظ');
  await go(m, 'stock', 'moves');
  await m.evaluate(() => actions['move-form']());
  await act(m, 'ln-add');
  await top(m).locator('.it', { hasText: 'رز' }).click();
  await top(m).locator('[data-ln] input').fill('5');
  await top(m).locator('form [type=submit]').click();
  await toast(m, '✓');
  await go(m, 'parties', 'customer');
  await m.locator('#list .it', { hasText: 'خالد' }).click();
  await act(m, 'inst-new');
  await fill(m, { total: '10000', count: '2' }, '✓');
  await shut(m);
  const trial = (await m.evaluate(() => call('report', { name: 'trial' }))).report;
  assert.equal(trial.balanced, true, 'الميزان غير متوازن');

  // ===== العملات والصناديق: ليرة تركية مربوطة بالسوق، وفاتورة بها، وصندوق يُضاف ويُسحب منه ويُحذف =====
  await go(m, 'money', 'cur');
  await act(m, 'cur-live');
  await toast(m, 'تحدّثت الأسعار');
  await m.fill('#view [data-filter=q]', 'تركي');
  await m.locator('#list [data-act=cur-add][data-code=TRY]').click();
  await m.locator('#view .it', { hasText: 'ليرة تركية' }).getByText('مربوطة').waitFor();
  await m.locator('#view .it', { hasText: 'ليرة تركية' }).first().click();
  await fill(m, { auto: false, per: '40' }, 'حُفظ');
  await m.locator('#view .it', { hasText: 'سعر ثابت' }).getByText('40').waitFor();
  await go(m, 'money', 'boxes');
  await act(m, 'account-form');
  await fill(m, { name: 'صندوق تركيا', cur: 'TRY' }, 'حُفظ');
  await m.locator('.box', { hasText: 'صندوق تركيا' }).locator('[data-act=box-money][data-kind=box_add]').click();
  await fill(m, { amount: '500' }, 'أُضيف الرصيد');
  await m.locator('.box', { hasText: 'صندوق تركيا' }).locator('[data-act=box-money][data-kind=box_take]').click();
  await fill(m, { amount: '100' }, 'سُجّل السحب');
  await m.locator('.box', { hasText: 'صندوق تركيا' }).getByText('₺400').waitFor();
  await shot(m, '13-boxes');
  await go(m, 'sell');
  await cart(m, ['زيت']); // 3.5$ × 40 = 140 ل.ت
  await m.locator('[data-change=cart-cur]').selectOption('TRY');
  await m.locator('#cart .tot.big', { hasText: '₺140' }).waitFor();
  await save(m, 'فاتورة بيع');
  await top(m).locator('.grand', { hasText: '₺140' }).waitFor();
  await shot(m, '13-try');
  await act(m, 'void');
  await act(m, 'ask-ok');
  await toast(m, 'أُلغيت');
  await shut(m);
  await go(m, 'money', 'boxes');
  await m.locator('.box', { hasText: 'صندوق تركيا' }).locator('[data-act=box]').click();
  await act(m, 'box-del');
  await fill(m, { to: '1103' }, 'حُذف الصندوق');
  await m.locator('.box', { hasText: 'البنك' }).getByText('₺400').waitFor();
  assert.equal(await m.locator('.box', { hasText: 'صندوق تركيا' }).count(), 0);

  // ===== الربط بالدولار: دين يتغير مع سعره، ثم يصير ثابتاً، وصندوق قيمته بسعر يوم التسجيل =====
  const owes = () => m.evaluate(async () => { const c = (await call('customers', { q: 'مربوط' })).list[0]; return [c.total.SYP || 0, c.total.USD || 0]; });
  const per = await m.evaluate(() => perUsd('SYP')), usd = (syp) => Math.round(syp * 100 / per);
  await go(m, 'parties', 'customer');
  await act(m, 'party-form');
  await fill(m, { name: 'مربوط', acc_cur: 'USD' }, 'حُفظ');
  await see(m, 'يتغير مع سعر الدولار');
  await act(m, 'money-form', 'رصيد سابق');
  await fill(m, { amount: '50000' }, 'حُفظ');
  assert.deepEqual(await owes(), [0, usd(50000)]);
  await act(m, 'money-form', 'قبض منه'); // بالليرة، ولا يختار الدين الذي يُسدَّد
  await fill(m, { amount: '30000' }, 'حُفظ');
  await receipt(m);
  await act(m, 'close');
  const left = usd(50000) - usd(30000);
  assert.deepEqual(await owes(), [0, left]);
  await act(m, 'party-link');
  await fill(m, { acc_cur: 'SYP', acc_conv: true }, 'حُفظ');
  await see(m, 'ثابت بـ');
  assert.deepEqual(await owes(), [Math.round(left * per), 0]);
  await shot(m, '13-link');
  await shut(m);
  await go(m, 'money', 'boxes');
  const lira = m.locator('.box').first();
  await lira.locator('[data-act=box]').click();
  await act(m, 'box-fix', 'ثابتة');
  await toast(m, 'ثابتة بسعر يوم التسجيل');
  await top(m).locator('[data-act=box-fix][aria-pressed=true]', { hasText: 'ثابتة' }).waitFor();
  await shut(m);
  await lira.getByText('ثابتة بسعر التسجيل').waitFor();

  // استيراد مواد من إكسل: مادة جديدة، وسطر خاطئ يُقال سببه
  const csv = path.join(shots, 'items.csv');
  writeFileSync(csv, '\ufeffالاسم;السعر;العملة\r\n"شاي ""أحمد""";25000;SYP\r\n;5;USD\r\n');
  await go(m, 'stock');
  await m.evaluate(() => actions['items-io']());
  const imp = m.waitForEvent('filechooser');
  await act(m, 'items-import');
  await (await imp).setFiles(csv);
  await see(m, 'نتيجة الاستيراد');
  await shot(m, '13-import');
  await shut(m);
  await m.locator('#list .it', { hasText: 'شاي "أحمد"' }).waitFor();

  // ===== النسخ الاحتياطي في ملف، ويُستعاد على جهاز جديد ثم فوق بيانات موجودة =====
  await go(m, 'settings', 'backup');
  await shot(m, '14-backup');
  const dl = m.waitForEvent('download');
  await act(m, 'backup-file');
  const file = await dl;
  assert.match(file.suggestedFilename(), /^mohasib-\d{4}-\d\d-\d\d\.mhb$/);
  const saved = path.join(shots, file.suggestedFilename());
  await file.saveAs(saved);
  await toast(m, 'حُفظت النسخة');

  const r = await page(rUrl);
  const first = r.waitForEvent('filechooser');
  await act(r, 'restore-file');
  await (await first).setFiles(saved);
  await toast(r, 'رجعت البيانات');
  const same = async () => {
    await go(r, 'parties', 'customer');
    await r.locator('#list .it', { hasText: 'خالد' }).getByText('10,000 ل.س').waitFor();
    assert.equal(await r.evaluate(async () => (await call('items', { q: 'رز' }))[0].qty), 20000);
  };
  await same();
  await shot(r, '15-restored');
  await go(r, 'settings', 'backup');
  const chooser = r.waitForEvent('filechooser');
  await act(r, 'restore-file');
  await (await chooser).setFiles(saved);
  await act(r, 'ask-ok');
  await toast(r, 'رجعت البيانات');
  await same();

  // كل الأقسام على شاشة سطح المكتب بلا أخطاء
  await m.setViewportSize({ width: 1280, height: 800 });
  for (const k of await m.evaluate(() => NAV.filter(visible))) {
    await go(m, k);
    for (const t of await m.evaluate((k) => (PAGES[k].tabs ? PAGES[k].tabs().map((x) => x[0]) : ['']), k)) {
      await go(m, k, t);
      assert.doesNotMatch(await m.locator('#view').innerText(), /undefined|NaN|\[object/, `${k}/${t}`);
    }
    await shot(m, '20-' + k);
  }

  // الحركة تبقى على جهاز سريع، وتتوقف وحدها على جهاز لا يلحق بها. والرسالة تبقى حتى تُرى
  const quick = await browser.newContext({ viewport: { width: 390, height: 844 } }), q = await quick.newPage();
  await q.goto(m.url());
  await q.waitForFunction(() => document.querySelector('#topbar h1'));
  const open = (block) => q.evaluate(async (block) => {
    const busy = () => { const end = performance.now() + block; while (performance.now() < end); if (block && !stop) requestAnimationFrame(busy); };
    let stop = false;
    for (let i = 0; i < 3; i++) { sheet('حركة', ''); stop = false; busy(); await new Promise((r) => setTimeout(r, 700)); stop = true; closeSheet(); await new Promise((r) => setTimeout(r, 250)); }
    return calm();
  }, block);
  assert.equal(await open(0), false, 'توقفت الحركة على جهاز سريع');
  assert.equal(await open(160), true, 'لم تتوقف الحركة على جهاز بطيء');
  assert.equal(await q.evaluate(async () => {
    toast('رسالة');
    const end = performance.now() + 2500; while (performance.now() < end);
    await new Promise((r) => setTimeout(r, 800));
    return $('#toast').hidden;
  }), false, 'اختفت الرسالة قبل أن تُرسم');
  await quick.close();

  assert.deepEqual(errors, [], 'أخطاء في المتصفح');
  console.log('✓ اختبار الواجهة نجح. الصور في', shots);
} catch (err) {
  // صورة لكل صفحة عند الفشل للمساعدة في معرفة السبب
  let i = 0;
  for (const p of ctx.pages()) await p.screenshot({ path: path.join(shots, `fail-${i++}.png`) }).catch(() => {});
  throw err;
} finally {
  await browser.close();
  for (const p of procs) p.kill();
  fx.close();
}
