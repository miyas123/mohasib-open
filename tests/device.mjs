// يشغّل البرنامج المبني نفسه (لا الواجهة في متصفح): يعمل عليه المدير قليلاً، ثم يُغلق ويُفتح وتبقى البيانات.
//   node tests/device.mjs windows "$LOCALAPPDATA/Mohasib Open/MohasibOpen.exe"     بعد فتح منفذ الفحص في السجل (release.yml)
//   node tests/device.mjs android app.apk     محاكي بصورة google_apis (تسمح بفحص صفحة التطبيق عبر adb)
// وعلى أندرويد أيضاً: الشاشة لا تختفي تحت أشرطة النظام ولوحة المفاتيح، وزر الرجوع، والكاميرا، وقارئ باركود يوصل
// بالهاتف، والهاتف جهاز مدير يخدم موظفاً على هذا الحاسوب (devserver)، ونسخة احتياطية
// تُحفظ في ملف وتُستعاد، ثم الهاتف جهاز موظف لمدير على هذا الحاسوب: على الشبكة المحلية، وبعد أن ينقطع المدير ويعود.
// صور كل خطوة في SHOTS_DIR. وUPDATE=<ملف>: يبدأ العمل على النسخة المعطاة ثم يحدّثها بهذا الملف، فتبقى البيانات.
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const [platform, file, abi] = process.argv.slice(2);
const shots = process.env.SHOTS_DIR || 'shots';
mkdirSync(shots, { recursive: true });
const update = process.env.UPDATE;
const PKG = 'app.mohasib.community';
const PORT = 9222;
const BARCODE = '6210001000013'; // في الصورة tests/barcode.png التي يضعها scripts/emulator.sh أمام كاميرا المحاكي
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const step = (s) => console.log(new Date().toISOString().slice(11, 19), s);
// كل الأعطال تُجمع وتُعرض في النهاية: التشغيل على المحاكي طويل، فلا يتوقف عند أولها
const failed = [];
const fail = (msg) => { failed.push(msg); step('✗ ' + msg); };
const check = (ok, msg) => ok || fail(msg);
async function phase(name, fn) {
  try { return await fn(); } catch (e) {
    fail(`${name}: ${e.message}`);
    if (platform === 'android') await android.shot(`fail-${failed.length}`);
  }
}

/** يعيد المحاولة حتى تنجح `fn` بقيمة */
async function until(what, fn, secs = 40) {
  let last;
  for (const end = Date.now() + secs * 1000; Date.now() < end; await sleep(500)) {
    try { const v = await fn(); if (v) return v; } catch (e) { last = e; }
  }
  throw new Error(`لم يظهر خلال ${secs} ثانية: ${what}${last ? ` (${last.message})` : ''}`);
}

const adb = (...a) => execFileSync('adb', a, { encoding: 'utf8', maxBuffer: 64 << 20, stdio: ['ignore', 'pipe', 'inherit'], timeout: 180000 }).trim();
const android = {
  install(apk) { adb('install', '-r', ...(abi ? ['--abi', abi] : []), apk); },
  start() { adb('shell', 'am', 'start', '-W', '-n', `${PKG}/.MainActivity`); },
  async forward() {
    const pid = await until('عملية التطبيق', () => adb('shell', 'pidof', PKG));
    adb('forward', `tcp:${PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  },
  stop() { adb('shell', 'am', 'force-stop', PKG); },
  /** كأنه ثُبّت الآن. إغلاق ما كان مفتوحاً يتأخر عن مسح البيانات، فيُغلق ما يُفتح بعده فوراً */
  async clear() { adb('shell', 'pm', 'clear', PKG); await sleep(5000); },
  async shot(name) {
    await sleep(1500); // ما يظهر على شاشة المحاكي يتأخر عن الصفحة
    writeFileSync(path.join(shots, name + '.png'), execFileSync('adb', ['exec-out', 'screencap', '-p'], { maxBuffer: 64 << 20 }));
  },
};
let exe;
const windows = {
  install(setup) { execFileSync(setup, ['/S']); },
  start() {
    exe = spawn(file, { stdio: 'inherit' });
    exe.ended = new Promise((r) => exe.once('exit', (code) => { step(`انتهى البرنامج (${code})`); r(); }));
  },
  forward() {},
  async stop() { exe.kill(); await exe.ended; },
  async shot(name, page) { writeFileSync(path.join(shots, name + '.png'), Buffer.from((await page.send('Page.captureScreenshot')).data, 'base64')); },
};
const device = { android, windows }[platform];

const READY = 'header .shop, #full .gate, #topbar h1'; // الأول في الإصدارات قبل 2.3
/** صفحة البرنامج عبر بروتوكول الفحص (CDP)، بلا مكتبات */
async function open() {
  await device.start();
  await device.forward();
  return until('صفحة البرنامج', async () => {
    // قد يعيد أندرويد إنشاء الشاشة أول التشغيل فتبقى الصفحة القديمة بين الصفحات: المقصودة هي التي ظهرت فيها الواجهة
    for (const t of await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()) {
      if (t.type !== 'page' || !t.url.includes('tauri')) continue;
      const page = await attach(t.webSocketDebuggerUrl);
      if (await page.eval(`!!${page.find(READY)}`)) return page;
      page.leave();
    }
  }, 120);
}

async function attach(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = () => no(new Error('تعذر فحص الصفحة')); });
  const wait = new Map();
  let id = 0;
  ws.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { wait.get(m.id)(m); wait.delete(m.id); } };
  ws.onclose = () => { for (const end of wait.values()) end({ error: { message: 'أُغلقت صفحة البرنامج' } }); wait.clear(); };
  return {
    send: (method, params = {}) => new Promise((ok, no) => {
      if (ws.readyState !== 1) return no(new Error('أُغلقت صفحة البرنامج'));
      wait.set(++id, (m) => (m.error ? no(new Error(m.error.message)) : ok(m.result)));
      ws.send(JSON.stringify({ id, method, params }));
    }),
    async eval(js) {
      const r = await this.send('Runtime.evaluate', { expression: js, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
      return r.result.value;
    },
    /** عنصر ظاهر فيه النص */
    find: (sel, text = '') => `[...document.querySelectorAll(${JSON.stringify(sel)})].find((e) => e.getClientRects().length && e.textContent.includes(${JSON.stringify(text)}))`,
    see(sel, text, secs) { return until(`${sel} ${text || ''}`, () => this.eval(`!!${this.find(sel, text)}`), secs); },
    async click(sel, text) { await this.see(sel, text); await this.eval(`${this.find(sel, text)}.click()`); },
    async fill(sel, v) { await this.see(sel); await this.eval(`{ const e = ${this.find(sel)}; e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); }`); },
    call(cmd, args = {}) { return this.eval(`call(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`); },
    shot(name) { return device.shot(name, this); },
    leave() { ws.close(); },
    close() { ws.close(); return device.stop(); },
  };
}

const go = (p, page, tab = '') => p.eval(`go(${JSON.stringify(page)}, ${JSON.stringify(tab)})`);
const submit = (p) => p.click('.sheet:last-child [type=submit]');
const shut = (p) => p.eval('closeAll()');
/** بيع نقدي من الشاشة. على الهاتف تُفتح الفاتورة فوق المواد */
async function sell(p, item) {
  await go(p, 'sell');
  await p.click('#goods .good', item);
  if (platform === 'android') await p.click('.pos-go', '1');
  await p.click('#cart [data-act=cart-save]');
  await p.see('.sheet h2', 'فاتورة بيع');
}

async function manager() {
  let p = await open();
  await p.shot('1-welcome');
  step(`يعمل البرنامج: ${await p.eval('navigator.userAgent.match(/Chrome\\/[\\d.]+/)[0]')}، الشاشة ${await p.eval('innerWidth + "x" + innerHeight + " @" + devicePixelRatio')}`);
  if (update) {
    // شاشات الإصدار القديم تختلف: تُدخل البيانات بأوامره نفسها
    await p.call('setup_manager', { shop_name: 'محل الأمل', name: 'أبو أحمد' });
    const { id } = await p.call('item_save', { name: 'سكر', cur: 'SYP', price: '12500', barcode: BARCODE, qty: '10', cost: '10000' });
    await p.call('sale', { lines: [{ item: id, qty: '1' }] });
  } else {
    await p.click('[data-act=setup-mode]', 'هذا جهاز المدير');
    if (platform === 'android') await phase('لوحة المفاتيح', () => keyboard(p));
    await p.fill('#f-shop', 'محل الأمل');
    await p.fill('#f-me', 'أبو أحمد');
    await p.click('#setup-form [type=submit]');
    await p.see('.sheet');
    await shut(p);
    await go(p, 'stock');
    await p.click('#view [data-act=item-form]');
    for (const [k, v] of Object.entries({ name: 'سكر', price: '١٢٥٠٠', barcode: BARCODE, qty: '10', cost: '10000' })) await p.fill('#f-' + k, v);
    await submit(p);
    await p.see('#toast', 'حُفظت المادة');
    await sell(p, 'سكر');
    await p.shot('2-invoice');
    if (platform === 'android') await phase('زر الرجوع والباركود', async () => { await back(p); await camera(p); await scanner(p); });
    await phase('الطباعة والمشاركة', () => paper(p));
  }
  const { version } = await p.call('status');
  step(`الإعداد وصنف وبيع، الإصدار ${version}`);
  await p.close();
  if (update) device.install(update);

  p = await open();
  await p.see('#topbar h1');
  check((await p.call('status')).shop_name === 'محل الأمل', 'ضاع اسم المحل بعد إغلاق البرنامج');
  check((await p.call('sales')).length === 1 && (await p.call('items'))[0].qty === 9000, 'ضاع البيع أو المخزون بعد إغلاق البرنامج');
  await p.shot('4-home');
  step(`أُغلق وفُتح والبيانات باقية، الإصدار ${(await p.call('status')).version}`);
  return p;
}

/** لمسة على شاشة الهاتف في وسط العنصر (أشرطة النظام فوق الواجهة وتحتها متقاربة الارتفاع) */
async function tap(p, sel) {
  const h = adb('shell', 'wm size').match(/x(\d+)/)[1];
  const at = await p.eval(`(() => { const r = ${p.find(sel)}.getBoundingClientRect(), d = devicePixelRatio; return [(r.x + r.width / 2) * d, (r.y + r.height / 2) * d + (${h} - innerHeight * d) / 2].map(Math.round); })()`);
  adb('shell', 'input', 'tap', ...at.map(String));
}

/** لمسة على عنصر في شاشة من شاشات النظام */
async function touch(what, re) {
  const [x1, y1, x2, y2] = await until(what, () => {
    // يُحذف الملف أولاً: إن فشلت القراءة (والشاشة تتبدّل) بقي فيه وصف الشاشة السابقة
    const nodes = adb('shell', 'rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml >/dev/null && cat /sdcard/ui.xml').match(/<node [^>]*>/g);
    return nodes.find((n) => re.test(n) && n.includes(' enabled="true"')).match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/).slice(1).map(Number);
  });
  adb('shell', 'input', 'tap', String((x1 + x2) >> 1), String((y1 + y2) >> 1));
}

const top = () => adb('shell', 'dumpsys activity activities').split('\n').find((l) => /topResumedActivity|mResumedActivity/.test(l)) || '';

/** الواجهة داخل الجزء الظاهر من الشاشة، ولوحة المفاتيح لا تغطي الخانة */
async function keyboard(p) {
  const [w, h] = adb('shell', 'wm size').match(/(\d+)x(\d+)/).slice(1).map(Number);
  const view = () => p.eval('({ h: Math.round(innerHeight * devicePixelRatio), w: Math.round(innerWidth * devicePixelRatio), top: document.querySelector("header").getBoundingClientRect().top })');
  const full = await view();
  step(`الشاشة ${w}x${h}، والواجهة ${JSON.stringify(full)}`);
  adb('shell', 'settings put secure show_ime_with_hard_keyboard 1');
  await tap(p, '#f-me');
  await until('لوحة المفاتيح', () => /mInputShown=true/.test(adb('shell', 'dumpsys input_method')), 15).catch(() => step('لم يؤكد النظام ظهور لوحة المفاتيح'));
  await sleep(1500);
  const open = await view();
  step(`مع لوحة المفاتيح: ${JSON.stringify(open)}`);
  await p.shot('1-keyboard');
  check(full.h < h, 'الواجهة تحت شريط الحالة أو أزرار الهاتف');
  check(open.h < full.h - 200, 'لوحة المفاتيح تغطي الواجهة');
  adb('shell', 'input keyevent 111');
}

/** زر الرجوع يغلق النافذة المفتوحة، ثم يرجع صفحة صفحة، ثم ينزل البرنامج إلى الخلفية ولا تضيع الفاتورة */
async function back(p) {
  const press = async () => { adb('shell', 'input keyevent 4'); await sleep(1500); };
  await press();
  check(top().includes(PKG), 'زر الرجوع خرج من البرنامج والفاتورة مفتوحة');
  check(await p.eval('!layer()'), 'زر الرجوع لم يغلق الفاتورة');
  await p.click('#goods .good', 'سكر');
  await inCart(p, 1);
  for (let i = 0; i < 5 && top().includes(PKG); i++) await press();
  await until('الشاشة الرئيسية بعد زر الرجوع', () => top() && !top().includes(PKG), 10);
  await device.start();
  check(await p.eval('CART.lines.length === 1'), 'ضاعت الفاتورة بعد زر الرجوع');
  await go(p, 'sell');
  step('زر الرجوع');
}

const inCart = (p, qty) => until(`الصنف في السلة وكميته ${qty}`, () => p.eval(`CART.lines.length === 1 && CART.lines[0].qty === "${qty}"`), 60);

/** زر الرجوع يغلق الكاميرا حتى قبل أن يكتمل فتحها، ولمسها لا يضغط ما تحتها، والباركود أمامها يزيد الصنف في السلة */
async function camera(p) {
  const shown = () => adb('shell', 'dumpsys activity top').includes('GraphicOverlay'); // PreviewView يغيّر R8 اسمها
  const [state] = await Promise.all([p.eval('T.barcodeScanner.requestPermissions()'), touch('زر السماح بالكاميرا', /permission_allow(_foreground_only)?_button"/)]);
  check(state === 'granted', `إذن الكاميرا بعد السماح: ${state}`);
  // البحث عن رمز QR يبقيها مفتوحة: الذي أمامها باركود
  await p.eval('new Promise((r) => { scan(["QR_CODE"]); const t = setInterval(() => { if (scanning) return goBack(); clearInterval(t); r(); }, 100); })');
  await sleep(3000);
  step(`الكاميرا فوق البرنامج بعد رجوع سريع: ${shown()}`);
  await until('إغلاق الكاميرا بعد رجوع سريع', () => !shown(), 15);
  await tap(p, '#goods .good');
  await inCart(p, 2);
  await p.eval('void scan(["QR_CODE"])');
  await until('الكاميرا', shown, 20);
  await sleep(3000);
  await p.shot('3-camera');
  await tap(p, '#goods .good');
  await sleep(1500);
  check(await p.eval('CART.lines[0].qty === "2"'), 'لمس صورة الكاميرا ضغط صنفاً تحتها');
  adb('shell', 'input keyevent 4');
  await sleep(1500);
  check(!shown() && top().includes(PKG) && await p.eval('CART.lines.length === 1'), 'زر الرجوع لم يغلق الكاميرا وحدها');
  step('الكاميرا تُغلق بزر الرجوع');
  await p.click('[data-act=pos-scan]');
  await inCart(p, 3);
  check(!shown(), 'بقيت الكاميرا فوق البرنامج بعد القراءة');
  step('الكاميرا قرأت باركود الصنف');
}

/** قارئ باركود يوصل بالهاتف: لا يعيد الشاشة إلى بدايتها، وما يقرؤه يزيد الصنف في السلة */
async function scanner(p) {
  // لوحة مفاتيح كاملة بأسهم (UI_SET_EVBIT=EV_KEY وUI_SET_KEYBIT). أندرويد القديم بلا uinput: يُفحص ما يقرؤه فقط
  const keys = { id: 1, command: 'register', name: 'Scanner', vid: 1, pid: 1, bus: 'usb', configuration: [{ type: 100, data: [1] }, { type: 101, data: [...Array(127).keys()].slice(1).concat(353) }] };
  const usb = spawn('adb', ['shell', 'uinput', '-'], { stdio: ['pipe', 'inherit', 'inherit'] });
  usb.stdin.on('error', () => {});
  usb.stdin.write(JSON.stringify(keys) + '\n');
  await sleep(5000);
  step(`إعداد الشاشة: ${adb('shell', 'am get-config').split('\n')[0]}`);
  const read = async (qty) => {
    await p.eval('document.querySelector("#pos-q").focus()');
    adb('shell', `input text ${BARCODE} && input keyevent 66`);
    await inCart(p, qty);
  };
  await read(4);
  usb.kill();
  await sleep(3000);
  await read(5);
  step('قارئ الباركود');
}

/** أندرويد: نافذة الطباعة ونافذة المشاركة تُفتحان وزر الرجوع يعيد إلى البرنامج. ويندوز: ملف PDF والنسخة اليومية في المستندات */
async function paper(p) {
  await shut(p);
  const [sale] = await p.call('sales');
  await p.eval(`actions.doc(null, { doc: 'sale', id: ${JSON.stringify(sale.id)} }).then(() => 0)`);
  await p.see('.sheet h2', 'فاتورة بيع');
  if (platform !== 'android') {
    const pdf = await p.eval("paperPdf(layer().o.html('A4'), 'A4')");
    check(Buffer.from(pdf, 'base64').toString('latin1').startsWith('%PDF'), 'ملف PDF غير صالح');
    writeFileSync(path.join(shots, 'invoice.pdf'), Buffer.from(pdf, 'base64'));
    await p.call('local_backup');
    const { daily_backup: backup } = await p.call('status');
    check(/Mohasib/.test(backup.dir) && backup.at && !backup.error, `النسخة اليومية: ${JSON.stringify(backup)}`);
    return step(`ملف PDF، ونسخة يومية في ${backup.dir}`);
  }
  for (const [name, sel, re] of [['الطباعة A4', '[data-act=paper-print][data-k=A4]', /printspooler/i], ['الطباعة 80 مم', '[data-act=paper-print][data-k="80mm"]', /printspooler/i], ['مشاركة PDF', '[data-act=paper-file][data-k=pdf]', /chooser|resolver|intentresolver/i]]) {
    await p.click(sel);
    await until(`نافذة ${name}`, () => re.test(top()), 30).catch((e) => fail(`${e.message}: ${top()}`));
    await sleep(3000);
    await device.shot(`3-${sel.match(/paper-\w+/)[0]}-${name.length}`);
    for (let i = 0; i < 3 && !top().includes(PKG); i++) { adb('shell', 'input keyevent 4'); await sleep(1500); }
    check(top().includes(PKG), `لم يرجع البرنامج بعد ${name}`);
    step(name);
  }
  await shut(p);
}

/** نسخة من البرنامج على هذا الحاسوب */
async function desktop(dir, syncPort) {
  const srv = spawn('target/debug/devserver', ['--dir', dir, '--port', '8099', '--sync-port', String(syncPort), '--auto'], { stdio: ['ignore', 'pipe', 'inherit'] });
  await new Promise((r) => srv.stdout.once('data', r));
  return {
    async call(cmd, args = {}) {
      const r = await (await fetch(`http://127.0.0.1:8099/api/${cmd}`, { method: 'POST', body: JSON.stringify(args) })).json();
      if (r?.error) throw new Error(r.error);
      return r;
    },
    stop() { const end = new Promise((r) => srv.once('exit', r)); srv.kill(); return end; },
  };
}
const tmp = () => mkdtempSync(path.join(tmpdir(), 'mohasib-'));
/** رمز الربط نفسه بعنوان آخر لجهاز المدير: العنوان (4 بايت) والمنفذ (2) ثم المفتاح */
function pairAt(code, ip, port) {
  const raw = Buffer.from(code.slice(2), 'base64url');
  raw.set([...ip.split('.').map(Number), port >> 8, port & 255]);
  return 'MH' + raw.toString('base64url');
}

/** الهاتف جهاز المدير وهذا الحاسوب موظف: على خادم الهاتف مباشرة، وبعد أن تنطفئ شاشة الهاتف دقيقة */
async function serve(p) {
  const port = 47400; // عنوان المحاكي لا يُوصل إليه من خارجه: يُوصل إلى خادمه عبر adb
  const pc = await desktop(tmp(), 47500);
  try {
    adb('forward', `tcp:${port}`, 'tcp:47321');
    await pc.call('pair_join', { code: pairAt((await p.call('pair_code')).code, '127.0.0.1', port), name: 'سامر' });
    const [item] = await pc.call('items');
    const sale = async (when = '') => {
      const count = (await p.call('sales')).length;
      const t = Date.now();
      await pc.call('sale', { lines: [{ item: item.id, qty: '1' }] });
      await until(`بيع الموظف على هاتف المدير (${when || 'على الشبكة'})`, async () => { await pc.call('sync'); return (await p.call('sales')).length === count + 1; }, 90);
      step(`وصل بيع الموظف إلى هاتف المدير${when} في ${Date.now() - t}ms`);
    };
    await sale();
    adb('shell', 'input keyevent 223');
    await sleep(60000);
    adb('shell', 'input keyevent 224 && wm dismiss-keyguard');
    await sale(' بعد إطفاء الشاشة');
  } finally {
    await pc.stop();
  }
}

/** نسخة احتياطية تُحفظ في ملف من شاشة الملفات في أندرويد، ثم يستعيدها برنامج بلا بيانات */
async function backup(p) {
  const sum = async () => `${(await p.call('sales')).length} بيع، والباقي ${(await p.call('items'))[0].qty / 1000}`;
  const before = await sum();
  await p.eval("actions['backup-file']() && 0");
  await touch('زر الحفظ في شاشة الملفات', / text="save"/i);
  await p.see('#toast', 'حُفظت النسخة');
  await p.close();
  const files = adb('shell', 'ls -l /sdcard/Download/');
  step(`الملف: ${files}`);
  check(/\.mhb\s*$/m.test(files), 'غيّر أندرويد اسم ملف النسخة');
  // أمر input فيه يلمس بلا نوع الإصبع (TOOL_TYPE_UNKNOWN)، وشاشة ملفاته لا تفتح ملفاً إلا بلمس إصبع أو قلم
  if (adb('shell', 'getprop ro.build.version.sdk').trim() === '30') return step('الاستعادة من الملف لا تُفحص على أندرويد 11');
  await device.clear();
  p = await open();
  await p.click('[data-act=restore-file]');
  await touch('ملف النسخة في شاشة الملفات', / text="[^"]*\.mhb"/); // لا زر معاينته، فوصفه ينتهي باسم الملف أيضاً
  await p.see('#toast', 'رجعت البيانات');
  await p.see('#topbar h1');
  const after = await sum();
  check(after === before, `النسخة المستعادة تختلف: ${before} ثم ${after}`);
  await p.shot('6-restored');
  step(`حُفظت النسخة في ملف واستُعيدت منه: ${after}`);
}

/** الهاتف جهاز موظف، والمدير على هذا الحاسوب */
async function employee() {
  const dir = tmp();
  let pc = await desktop(dir, 47321);
  try {
    await pc.call('setup_manager', { shop_name: 'محل الأمل', name: 'أبو أحمد' });
    await pc.call('item_save', { name: 'زيت', cur: 'SYP', price: '9000', qty: '50', cost: '7000' });
    // 10.0.2.2: هذا الحاسوب على شبكة الهاتف نفسها كما في المحل. عنوانه الآخر خارجها، فلا يشمله حجب أندرويد 17 للشبكة المحلية
    const code = pairAt((await pc.call('pair_code')).code, '10.0.2.2', 47321);
    await device.clear();
    const p = await open();
    await p.click('[data-act=setup-mode]', 'هذا جهاز موظف');
    await p.fill('#f-me', 'سامر');
    await p.fill('#f-code', code);
    let t = Date.now();
    await p.click('#setup-form [type=submit]');
    await p.see('#toast', 'تم الربط', 90);
    check((await p.call('status')).shop_name === 'محل الأمل', 'لم تصل بيانات المحل إلى جهاز الموظف');
    step(`رُبط الهاتف بالمدير في ${Date.now() - t}ms`);
    await sell(p, 'زيت');
    await shut(p);
    await until('بيع الموظف عند المدير', async () => (await pc.call('sales')).length === 1);
    step('وصل بيع الموظف إلى المدير');
    await p.shot('7-employee');

    // المدير مغلق: يبقى البيع على الهاتف، ويصل وحده حين يعود
    await pc.stop();
    await sell(p, 'زيت');
    await until('البيع ينتظر على الهاتف', async () => { const s = await p.call('status'); return s.pending > 0 && s.sync_error; }, 60);
    pc = await desktop(dir, 47321);
    t = Date.now();
    await until('البيع المنتظر عند المدير', async () => (await pc.call('sales')).length === 2, 90);
    step(`وصل البيع المنتظر بعد عودة المدير في ${Date.now() - t}ms`);
    await p.close();
  } finally {
    await pc.stop();
  }
}

if (platform === 'android') {
  // نافذة «لا يستجيب» لبرنامج من النظام فُتحت أثناء إقلاع المحاكي تبقى فوق كل شيء وتأخذ اللمسات
  for (let i = 0; i < 5 && adb('shell', 'dumpsys window windows').includes('Application Not Responding'); i++) {
    await touch('زر الانتظار في نافذة «لا يستجيب»', /id\/aerr_wait"/);
    await sleep(2000);
  }
  device.install(file);
  step(`ثُبّت التطبيق ${abi || ''}`);
}
const p = await phase('جهاز المدير', manager);
if (platform === 'android') {
  if (p && !update) await phase('الهاتف جهاز المدير', () => serve(p));
  if (p && !update) await phase('النسخة الاحتياطية', () => backup(p));
  await device.stop();
  await phase('جهاز الموظف', employee);
} else await p?.close();
console.log(failed.length ? `\n${failed.length} عطل:\n- ${failed.join('\n- ')}` : '\n✓ البرنامج يعمل');
process.exit(failed.length ? 1 : 0);
