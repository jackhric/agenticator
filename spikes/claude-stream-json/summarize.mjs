import { readFileSync } from 'node:fs';
for (const l of readFileSync(process.argv[2], 'utf8').trim().split('\n')) {
  const o = JSON.parse(l);
  let t;
  try { const m = JSON.parse(o.line); t = `${m.type}/${m.subtype ?? m.request?.subtype ?? m.response?.subtype ?? ''} ${JSON.stringify(m).slice(0, 140)}`; } catch { t = o.line.slice(0, 200); }
  console.log(o.t, o.dir, t);
}
