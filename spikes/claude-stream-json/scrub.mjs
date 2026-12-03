import { readFileSync, writeFileSync, readdirSync } from 'node:fs';
import { homedir, userInfo } from 'node:os';
import { join } from 'node:path';

const dir = process.argv[2] ?? 'fixtures';
const work = process.env.AGT_SPIKE_WORK;
if (!work) throw new Error('AGT_SPIKE_WORK must be set');

const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const rules = [
  [new RegExp(esc(work), 'g'), '<WORK>'],
  [new RegExp(esc(work.replaceAll('/', '-')), 'g'), '<WORK_ENCODED>'],
  [new RegExp(esc(homedir()), 'g'), '<HOME>'],
  [/\/run\/user\/\d+\/cc-socks\/\d+\.sock/g, '<RUNTIME_DIR>/cc-socks/<PID>.sock'],
];
const extra = (process.env.AGT_SPIKE_SCRUB ?? '').split(',').filter(Boolean);
for (const e of extra) rules.push([new RegExp(esc(e), 'gi'), '<REDACTED>']);
rules.push([new RegExp(esc(userInfo().username), 'g'), '<USER>']);

const keyed = { email: '<EMAIL>', organization: '<ORG_NAME>', stored_login_organization_uuid: '<ORG_UUID>', credential_expires_at: '<TIMESTAMP>', pid: 0, subscriptionType: '<PLAN>' };
const redactKeys = (o) => {
  let changed = false;
  if (Array.isArray(o)) { for (const x of o) changed = redactKeys(x) || changed; return changed; }
  if (o && typeof o === 'object') {
    for (const k of Object.keys(o)) {
      if (k in keyed && o[k] !== keyed[k]) { o[k] = keyed[k]; changed = true; }
      else changed = redactKeys(o[k]) || changed;
    }
  }
  return changed;
};

const trim = (m) => {
  let changed = redactKeys(m);
  const cut = (o, k, n) => { if (Array.isArray(o?.[k]) && o[k].length > n) { o[k] = o[k].slice(0, n); changed = true; } };
  if (m?.type === 'control_response') cut(m.response?.response, 'commands', 3);
  if (m?.type === 'system' && m.subtype === 'init') { cut(m, 'slash_commands', 3); cut(m, 'skills', 3); }
  if (m?.type === 'control_response' && m.response?.response?.agents) cut(m.response.response, 'agents', 5);
  return changed;
};

for (const f of readdirSync(dir).filter((x) => x.endsWith('.ndjson'))) {
  const p = join(dir, f);
  const lines = readFileSync(p, 'utf8').trim().split('\n').map((l) => {
    let text = l;
    for (const [re, to] of rules) text = text.replace(re, to);
    const rec = JSON.parse(text);
    let m;
    try { m = JSON.parse(rec.line); } catch { return text; }
    if (!trim(m)) return text;
    rec.line = JSON.stringify(m);
    return JSON.stringify(rec);
  });
  writeFileSync(p, lines.join('\n') + '\n');
}
