// جهاز مدير وجهاز موظف (وثانٍ)، كل منهما برنامج مستقل ببياناته، على الشبكة المحلية وحدها. كل السيناريوهات، ثم تُعاد من جديد.
//   cargo build -p mohasib-core --bin devserver && node tests/two-devices.mjs     (ROUNDS=2 هو الافتراضي)
// A manager device and employee devices as separate processes over the local network. Every scenario runs twice from scratch.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BIN = process.env.BIN || 'target/debug/devserver', ROUNDS = Number(process.env.ROUNDS || 2), procs = new Set();
let port = 18600, passed = 0;
const failed = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const check = (name, ok, info = '') => { if (ok) passed++; else failed.push(name); console.log(`  ${ok ? '✓' : '✗'} ${name}${ok ? '' : ': ' + (typeof info === 'string' ? info : JSON.stringify(info))}`); };
const eq = (name, got, want) => check(name, JSON.stringify(got) === JSON.stringify(want), `وُجد ${JSON.stringify(got)} والمتوقع ${JSON.stringify(want)}`);
const no = async (name, call, re) => { const e = await call.then(() => '', (x) => x.message); check(name, re.test(e), e || 'قُبل'); };

async function start(dir = mkdtempSync(join(tmpdir(), 'mohasib-two-')), sync = 0) {
  const http = port++;
  sync = sync || http + 2000;
  const p = spawn(BIN, ['--dir', dir, '--port', http, '--ui', 'ui', '--sync-port', sync], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, MOHASIB_FX_URL: 'http://127.0.0.1:9' } });
  procs.add(p);
  await new Promise((ok, bad) => { p.stdout.once('data', ok); p.once('exit', () => bad(new Error('devserver لم يعمل'))); });
  const f = async (cmd, a = {}) => {
    const r = await fetch(`http://127.0.0.1:${http}/api/${cmd}`, { method: 'POST', body: JSON.stringify(a) }), j = await r.json();
    if (!r.ok) throw new Error(`${cmd}: ${j.error}`);
    return j;
  };
  f.stop = () => new Promise((r) => { procs.delete(p); p.once('exit', r); p.kill(); });
  return Object.assign(f, { dir, sync });
}

const qty = async (d, id) => (await d('items')).find((i) => i.id === id).qty / 1000;
/** ما يجب أن يتطابق على كل الأجهزة: المواد وكمياتها وأسعارها، والزبائن وأرصدتهم */
async function state(d) {
  const items = (await d('items')).map((i) => [i.id, i.name, i.qty, i.price]).sort();
  const parties = (await d('customers')).list.map((c) => { const { last, cost, ...x } = c; return x; }).sort((a, b) => (a.id < b.id ? -1 : 1));
  return JSON.stringify({ items, parties });
}
async function books(m) {
  const r = async (name) => (await m('report', { name })).report;
  const [trial, balance, stock, accounts] = [await r('trial'), await r('balance'), await r('inventory'), await m('accounts')];
  return trial.balanced && balance.balanced && Math.abs(stock.total.SYP - accounts.find((x) => x.name === 'المخزون').total.SYP) <= 1;
}

async function round() {
  console.log(' الإعداد والربط');
  let m = await start(), e = await start();
  await m('setup_manager', { shop_name: 'محل الأمل', name: 'المدير' });
  await m('settings', { rate: '13000' });
  const item = async (name, price, n, cost) => (await m('item_save', { name, cur: 'SYP', price, qty: n, cost })).id;
  const sugar = await item('سكر', '12000', '100', '10000'), oil = await item('زيت', '35000', '40', '30000');
  const khaled = (await m('customer_save', { name: 'خالد' })).id;
  const samer = { name: 'سامر', pin: '1111', perms: ['return', 'discount'] };
  samer.id = (await m('staff_save', samer)).id;
  await no('رمز ربط خاطئ يُرفض', e('pair_join', { code: 'MHabc', name: 'سامر' }), /رمز الربط غير صحيح/);
  const code = (await m('pair_code')).code;
  await e('pair_join', { code, name: 'هاتف سامر' });
  eq('الموظف استلم بيانات المحل', [(await e('status')).shop_name, (await e('items')).length, (await e('status')).sync_error], ['محل الأمل', 2, null]);
  const other = await start();
  await no('الرمز لجهاز واحد فقط', other('pair_join', { code, name: 'غريب' }), /استُعمل لجهاز آخر/);
  await no('جهاز مربوط لا يُربط ثانية', e('pair_join', { code, name: 'سامر' }), /مسبقاً/);

  console.log(' البيع في الاتجاهين');
  await e('login', { staff: samer.id, pin: '1111' });
  const s1 = await e('sale', { lines: [{ item: sugar, qty: '2' }] });
  await e('sync');
  eq('بيع الموظف وصل المدير ونقص المخزون', [(await m('sales')).some((s) => s.id === s1.id), await qty(m, sugar)], [true, 98]);
  await m('sale', { lines: [{ item: oil, qty: '1' }] });
  await e('sync');
  eq('بيع المدير نقص مخزون الموظف', await qty(e, oil), 39);
  eq('الموظف لا يرى فواتير غيره', (await e('sales')).length, 1);
  await e('sale', { customer: khaled, debt: true, lines: [{ item: sugar, qty: '5' }] });
  await e('payment', { customer: khaled, cur: 'SYP', amount: '20000' });
  const nour = (await e('customer_save', { name: 'نور', phone: '0944000222' })).id;
  await e('sync');
  check('دين ودفعة وزبون جديد من الموظف وصلت', (await m('customers')).list.some((c) => c.id === nour) && await state(m) === await state(e), await state(m));

  console.log(' الصلاحيات');
  await no('الموظف لا يضيف مادة', e('item_save', { name: 'x', cur: 'SYP', price: '1' }), /جهاز المدير فقط/);
  await no('الموظف لا يغيّر سعر الدولار', e('settings', { rate: '1' }), /جهاز المدير فقط/);
  await no('الموظف لا يحفظ نسخة احتياطية', e('backup_export'), /جهاز المدير فقط/);
  await no('الموظف لا يشتري بلا صلاحية', e('purchase', { lines: [{ item: sugar, qty: '1', price: '1' }] }), /./);
  await no('الموظف لا يلغي بلا صلاحية', e('void', { id: s1.id }), /./);
  await no('رمز دخول خاطئ', e('login', { staff: samer.id, pin: '9999' }), /غير صحيح/);
  const seen = JSON.stringify([await e('items'), await e('sales')]), costs = (v) => /"(cost|avg|val|profit)":-?[1-9]/.test(v);
  check('التكلفة والربح مخفيان عن الموظف', !costs(seen), seen.slice(0, 300));
  await e('sale_return', { id: s1.id, lines: [{ item: sugar, idx: 0, qty: '1' }] });
  await e('sync');
  eq('مرتجع الموظف المسموح أعاد المخزون', [await qty(m, sugar), await qty(e, sugar)], [94, 94]);
  await m('staff_save', { ...samer, perms: ['return', 'discount', 'delete'] });
  await e('sync');
  const s2 = await e('sale', { lines: [{ item: oil, qty: '3' }] });
  await e('void', { id: s2.id });
  await e('sync');
  eq('صلاحية جديدة وصلت، والإلغاء أعاد المخزون', [await qty(m, oil), await qty(e, oil)], [39, 39]);

  console.log(' انقطاع الشبكة');
  const mdir = m.dir, msync = m.sync, edir = e.dir;
  await m.stop();
  for (let i = 0; i < 3; i++) await e('sale', { lines: [{ item: sugar, qty: '1' }] });
  await no('المدير غير متاح: سبب واضح', e('sync'), /تعذر الوصول إلى جهاز المدير/);
  eq('البيع محفوظ وينتظر', [(await e('status')).pending, await qty(e, sugar)], [3, 91]);
  await e.stop();
  e = await start(edir);
  eq('إغلاق جهاز الموظف لا يضيّع المنتظر', (await e('status')).pending, 3);
  m = await start(mdir, msync);
  await m('sale', { lines: [{ item: sugar, qty: '10' }] }); // باع المدير أيضاً قبل أن يتصل الموظف
  await e('sync');
  eq('عاد الاتصال: وصل كل شيء وتطابق الجهازان', [(await e('status')).pending, await qty(m, sugar), await state(m) === await state(e)], [0, 81, true]);
  await m.stop();
  m = await start(mdir); // منفذ جديد، كأن عنوان المدير تغيّر على الشبكة
  await e('sale', { lines: [{ item: oil, qty: '1' }] });
  await e('sync');
  eq('تغيّر عنوان المدير فوجده الموظف وحده', [await qty(m, oil), (await e('status')).pending], [38, 0]);

  console.log(' البيع فوق المتاح من جهازين');
  const last = (await m('item_save', { name: 'آخر قطعة', cur: 'SYP', price: '5000', qty: '1', cost: '4000', min_qty: '1' })).id;
  await e('sync');
  await m('sale', { lines: [{ item: last, qty: '1' }] });
  await m.stop();
  await no('بيع فوق المتاح يسأل أولاً', e('sale', { lines: [{ item: last, qty: '2' }] }), /سيصبح المخزون سالباً/);
  await e('sale', { lines: [{ item: last, qty: '1' }] }); // عند الموظف ما زالت قطعة
  m = await start(mdir, m.sync);
  await e('sync');
  const low = JSON.stringify((await m('alerts')).low);
  check('بيعت مرتين: الكمية -1 عند الجهازين، وفي تنبيهات المدير لأن للمادة حداً أدنى', await qty(m, last) === -1 && await qty(e, last) === -1 && low.includes(last), low);

  console.log(' أعمال المدير تصل إلى الموظف');
  await m('purchase', { force: true, vendor_name: 'مورد', lines: [{ item: sugar, qty: '50', price: '11000' }] });
  const wh = (await m('warehouse_save', { name: 'فرعي' })).id;
  await m('stock_move', { from: 'main', to: wh, lines: [{ item: sugar, qty: '30' }] });
  await m('stocktake', { lines: [{ item: oil, qty: '36' }] });
  await m('price_change', { pct: '10' });
  const s3 = await m('sale', { customer: khaled, debt: true, lines: [{ item: oil, qty: '2' }] });
  await m('sale', { replaces: s3.id, customer: khaled, debt: true, lines: [{ item: oil, qty: '1' }] });
  await e('sync');
  eq('شراء ومناقلة وجرد وتغيير أسعار وتعديل فاتورة', [await qty(e, sugar), await qty(e, oil), await state(m) === await state(e)], [131, 35, true]);

  console.log(' موظف ثانٍ، وإيقاف جهاز');
  await other('pair_join', { code: (await m('pair_code')).code, name: 'علي' });
  await Promise.all([1, 2, 3, 4].map((i) => (i % 2 ? e : other)('sale', { lines: [{ item: sugar, qty: String(i) }] })));
  await e('sync'); await other('sync'); await e('sync');
  eq('بيع جهازين معاً: الثلاثة متطابقة', [await qty(m, sugar), await state(m) === await state(e), await state(m) === await state(other)], [121, true, true]);
  await m('device_revoke', { id: (await m('devices')).find((d) => d.name === 'علي').id });
  await other('sale', { lines: [{ item: sugar, qty: '1' }] }).catch(() => {});
  await no('الجهاز الموقوف لا يتزامن', other('sync'), /أوقف المدير/);
  eq('ولا يصل بيعه', await qty(m, sugar), 121);

  console.log(' ضياع جهاز المدير');
  const { data } = await m('backup_export');
  await e('sale', { lines: [{ item: sugar, qty: '4' }] });
  await e('sync');
  await m.stop(); // ضاع بعد النسخة، وفيه بيع ليس فيها
  const n = await start();
  await no('ملف تالف لا يُستعاد', n('backup_import', { data: 'AAAA' }), /ليس نسخة احتياطية/);
  await n('backup_import', { data });
  eq('استُعيدت النسخة على جهاز جديد', [(await n('status')).role, await qty(n, sugar)], ['manager', 121]);
  await e('sync');
  eq('الموظف أكمل معه بلا ربط، وأعاد ما فات النسخة', [await qty(n, sugar), await state(n) === await state(e)], [117, true]);

  console.log(' النهاية');
  await e.stop(); await n.stop();
  const [n2, e2] = [await start(n.dir), await start(e.dir)];
  await e2('sync');
  check('بعد إعادة تشغيل الجهازين: متطابقان', await state(n2) === await state(e2));
  check('ميزان المراجعة والميزانية متوازنان، والمخزون يطابق الدفاتر', await books(n2));
  for (const p of procs) p.kill();
  procs.clear();
  await sleep(300);
}

const t = Date.now();
try {
  for (let i = 1; i <= ROUNDS; i++) { console.log(`الجولة ${i}`); await round(); }
} catch (e) { failed.push(e.message); console.log('✗', e); } finally { for (const p of procs) p.kill(); }
console.log(`\n${passed} فحصاً ناجحاً في ${ROUNDS} جولة، ${failed.length} فاشل، ${Math.round((Date.now() - t) / 1000)} ثانية${failed.length ? '\n- ' + failed.join('\n- ') : ''}`);
process.exit(failed.length ? 1 : 0);
