// فحص قبول بنود التدقيق:  cargo build -p mohasib-core --bin devserver && node tests/audit.mjs
// قياس السرعة (يبني 10,000 فاتورة): PERF=1 BIN=target/release/devserver node tests/audit.mjs
import { spawn } from 'node:child_process';
// force في الشراء: صندوق المحل الجديد فارغ، والبند 15 يسأل قبل أن يصير سالباً
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
const BIN = process.env.BIN || 'target/debug/devserver', procs = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let port = 18200, bad = 0;
const check = (id, ok, info) => { if (!ok) bad++; console.log(`${ok ? '✓' : '✗'} ${id}: ${info}`); };
async function start(dir = mkdtempSync(join(tmpdir(), 'mh-'))) {
  const http = port++, sync = http + 2000;
  const p = spawn(BIN, ['--dir', dir, '--port', http, '--ui', 'ui', '--sync-port', sync], { stdio: ['ignore', 'pipe', 'ignore'],
    env: { ...process.env, MOHASIB_FX_URL: 'http://127.0.0.1:9' } });
  procs.push(p);
  await new Promise((ok, no) => { p.stdout.once('data', ok); p.once('exit', () => no(new Error('devserver لم يعمل'))); });
  const f = async (cmd, a = {}) => {
    const r = await fetch(`http://127.0.0.1:${http}/api/${cmd}`, { method: 'POST', body: JSON.stringify(a) }), j = await r.json();
    if (!r.ok) throw new Error(j.error); return j;
  };
  f.err = (cmd, a) => f(cmd, a).then(() => '', (e) => e.message);
  f.stop = () => new Promise((r) => { p.once('exit', r); p.kill(); });
  return Object.assign(f, { dir, sync });
}
async function shop() { const m = await start(); await m('setup_manager', { shop_name: 'محل', name: 'مدير' }); return m; }
async function pairCode(m) { // عنوان المدير داخل الرمز يصبح هذا الجهاز
  const raw = Buffer.from((await m('pair_code')).code.slice(2), 'base64url');
  raw.set([127, 0, 0, 1, m.sync >> 8, m.sync & 255]); return 'MH' + raw.toString('base64url');
}
const stock = async (m) => (await m('report', { name: 'inventory' })).report.total.SYP / 100;
const books = async (m) => (await m('accounts')).find((x) => x.name === 'المخزون').total.SYP / 100;
const near = async (m) => { const s = await stock(m), b = await books(m); return [Math.abs(s - b) <= 1, `تقرير المخزون ${s}، الدفاتر ${b}`]; };
const NEG = 'سيصبح المخزون سالباً';

for (const [id, last] of [['1أ إلغاء بيع قديم', 'void'], ['1ب تعديل ملاحظة بيع قديم', 'edit']]) {
  const m = await shop(), i = (await m('item_save', { name: 'أ', cur: 'SYP', price: '300', qty: '10', cost: '100' })).id;
  const s = await m('sale', { lines: [{ item: i, qty: '5' }] });
  await m('purchase', { force: true, lines: [{ item: i, qty: '10', price: '200' }] });
  if (last === 'void') await m('void', { id: s.id }); else await m('sale', { replaces: s.id, note: 'ملاحظة', lines: [{ item: i, qty: '5' }] });
  check(id, ...await near(m));
}
{
  const m = await shop(), i = (await m('item_save', { name: 'أ', cur: 'SYP', price: '9000', qty: '1', cost: '7000' })).id;
  const a = { lines: [{ item: i, qty: '5' }] }, e = await m.err('sale', a);
  check('2أ بيع فوق المتاح يطلب تأكيداً', e.startsWith(NEG), e || 'قُبل بلا تحذير');
  if (e) await m('sale', { ...a, force: true });
  await m('purchase', { force: true, lines: [{ item: i, qty: '10', price: '8000' }] });
  check('2ب شراء بعد مخزون سالب', ...await near(m));
}
{
  const m = await shop(), code = await pairCode(m), a = await start(), b = await start();
  await a('pair_join', { code, name: 'الأول' });
  const e = await b.err('pair_join', { code, name: 'الثاني' });
  check('4 رمز الربط لجهاز واحد', !!e && (await m('devices')).length === 1, e || 'رُبط جهاز ثانٍ بالرمز نفسه');
}
{
  let m = await shop(), e = await start();
  const i = (await m('item_save', { name: 'زيت', cur: 'SYP', price: '9000', qty: '50', cost: '7000' })).id;
  await e('pair_join', { code: await pairCode(m), name: 'سامر' }); await e('sync');
  await m('sale', { lines: [{ item: i, qty: '1' }] }); await e('sync');
  const seen = (await e('sales')).length;
  check('9 الموظف لا يستلم مبيعات غيره من sales', seen === 0, `يرى ${seen}`);
  // جهاز موظف معدَّل: سعر 0.01 بلا صلاحية «price»، يُكتب في قاعدته والمدير مغلق
  await m.stop(); await e('sale', { lines: [{ item: i, qty: '1' }] }); await sleep(300); await e.stop();
  const db = new DatabaseSync(join(e.dir, 'mohasib.db')), row = db.prepare('SELECT id, body FROM ops WHERE cseq IS NULL').get(), body = JSON.parse(row.body);
  body.op.lines[0].price = 1; db.prepare('UPDATE ops SET body=? WHERE id=?').run(JSON.stringify(body), row.id); db.close();
  m = await start(m.dir); e = await start(e.dir);
  const old = new DatabaseSync(join(e.dir, 'mohasib.db')); old.prepare("UPDATE meta SET v=? WHERE k='manager_addr'").run(`127.0.0.1:${m.sync}`); old.close();
  await e('sync');
  const got = (await m('review_queue')).find((x) => x.id === row.id), sale = (await m('sales')).find((x) => x.id === row.id);
  check('3 سعر مخالف من موظف بلا صلاحية', !!sale && !!(got || {}).warn, !sale ? 'لم تصل الفاتورة' : (got || {}).warn || `قُبل السعر ${sale.lines[0].price / 100} بلا أي علامة`);
}
{
  const m = await shop(), i = (await m('item_save', { name: 'ض', cur: 'SYP', price: '5' })).id;
  const e = await m.err('sale', { force: true, lines: [{ item: i, qty: '999999999', price: '99999999999' }] });
  check('17 فاتورة تتجاوز حدّ الأرقام', !!e, e || 'حُفظت بمجموع خاطئ');
  const x = (await m('accounts')).find((a) => a.kind === 'expense').id, c = await m.err('expense', { account: x, cur: 'USD', amount: '1000' });
  check('15 صندوق سالب يطلب تأكيداً', c.startsWith('سيصبح الصندوق سالباً'), c || 'قُبل بلا تحذير');
}
if (process.env.PERF) {
  const m = await shop(), rows = Array.from({ length: 3000 }, (_, i) => ({ name: 'مادة ' + i, price: String(1000 + i), cost: '800', qty: '100000' }));
  await m('items_import', { rows });
  const ids = (await m('items')).map((i) => i.id), N = 10000;
  for (let i = 0; i < N; i++) await m('sale', { lines: [0, 1, 2].map((k) => ({ item: ids[(i * 7 + k * 131) % 3000], qty: '1' })) });
  const e = await start(), time = async (f) => { const t = Date.now(); await f(); return Date.now() - t; };
  const code = await pairCode(m), first = await time(() => e('pair_join', { code, name: 'س' }).then(() => e('sync')));
  await m('sale', { lines: [{ item: ids[0], qty: '1' }] });
  const one = await time(() => e('sync'));
  check('5أ الربط الأول (10,000 فاتورة)', first < 6000, first + ' ms (الهدف أقل من 6000)');
  check('5ب مزامنة فاتورة واحدة', one < 200, one + ' ms (الهدف أقل من 200)');
  const key = async (s) => JSON.stringify((await s('items')).map((i) => [i.id, i.qty]).sort());
  check('5ج تطابق الكميات', await key(m) === await key(e), 'المدير والموظف');
}
procs.forEach((p) => p.kill());
console.log(bad ? `\nبقي ${bad}` : '\nكل البنود سليمة');
process.exit(bad ? 1 : 0);
