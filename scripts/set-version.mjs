// يضبط رقم الإصدار في tauri.conf.json (من الوسم v2.0.1 مثلاً).
import { readFileSync, writeFileSync } from 'node:fs';

const v = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(v || '')) { console.error('رقم إصدار غير صحيح:', v); process.exit(1); }
const f = 'app/tauri.conf.json';
const c = JSON.parse(readFileSync(f, 'utf8'));
c.version = v;
writeFileSync(f, JSON.stringify(c, null, 2) + '\n');
console.log('الإصدار', v);
