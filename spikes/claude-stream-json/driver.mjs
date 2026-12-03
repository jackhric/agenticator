import { spawn, execFileSync } from 'node:child_process';
import { createWriteStream, existsSync, mkdirSync, readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [scenarioFile, outFile] = process.argv.slice(2);
const scenario = JSON.parse(readFileSync(scenarioFile, 'utf8'));
const { args = [], steps, permission = 'allow', initialize = true } = scenario;

const work = process.env.AGT_SPIKE_WORK ?? join(tmpdir(), 'agt-claude-spike');
const cwd = join(work, scenario.repo);
if (!existsSync(cwd)) {
  mkdirSync(cwd, { recursive: true });
  const git = (...a) => execFileSync('git', ['-c', 'user.email=spike@example.invalid', '-c', 'user.name=spike', ...a], { cwd });
  git('init', '-q', '-b', 'main');
  git('commit', '-q', '--allow-empty', '-m', 'init');
}

const env = {};
for (const [k, v] of Object.entries(process.env)) {
  if (/^(CLAUDE|ANTHROPIC|VSCODE|MCP_)/.test(k)) continue;
  env[k] = v;
}

const out = createWriteStream(outFile);
const t0 = Date.now();
const log = (dir, line) => out.write(JSON.stringify({ t: Date.now() - t0, dir, line }) + '\n');

const argv = [
  '-p', '--input-format', 'stream-json', '--output-format', 'stream-json', '--verbose',
  '--permission-prompts', 'host',
  ...(scenario.settingSources === null ? [] : ['--setting-sources', scenario.settingSources ?? '']),
  ...args,
];
log('meta', `cwd=<WORK>/${scenario.repo} claude ${argv.join(' ')}`);
const child = spawn('claude', argv, { cwd, env, stdio: ['pipe', 'pipe', 'pipe'] });

const send = (obj) => {
  const s = typeof obj === 'string' ? obj : JSON.stringify(obj);
  log('stdin', s);
  child.stdin.write(s + '\n');
};
const closeStdin = () => { log('meta', 'closing stdin'); child.stdin.end(); };

let stepIdx = 0;
const next = () => {
  const step = steps[stepIdx++];
  if (!step) return closeStdin();
  if (step.raw) { send(step.raw); return step.wait ? undefined : next(); }
  send({ type: 'user', message: { role: 'user', content: [{ type: 'text', text: step.text }] } });
};

const interrupt = (delay) => setTimeout(() => send({ type: 'control_request', request_id: 'req_interrupt_1', request: { subtype: 'interrupt' } }), delay);

const decide = (req) => {
  const { request_id, request } = req;
  if (permission === 'ignore') {
    if (scenario.closeStdinOnPermission) closeStdin();
    return;
  }
  const payload = permission === 'allow'
    ? { behavior: 'allow', updatedInput: request.input }
    : { behavior: 'deny', message: 'Denied by host: not permitted in this spike', ...(scenario.denyInterrupt ? { interrupt: true } : {}) };
  send({ type: 'control_response', response: { subtype: 'success', request_id, response: payload } });
};

createInterface({ input: child.stdout }).on('line', (line) => {
  log('stdout', line);
  let m;
  try { m = JSON.parse(line); } catch { return; }
  if (m.type === 'control_request' && m.request?.subtype === 'can_use_tool') decide(m);
  else if (m.type === 'result' || (m.type === 'control_response' && steps[stepIdx - 1]?.wait)) next();
  else if (m.type === 'assistant' && scenario.interruptOnToolUse && m.message.content.some((c) => c.type === 'tool_use')) interrupt(scenario.interruptOnToolUse);
});
createInterface({ input: child.stderr }).on('line', (line) => log('stderr', line));

const killer = setTimeout(() => { log('meta', 'driver timeout, killing'); child.kill('SIGKILL'); }, scenario.timeoutMs ?? 120000);
child.on('exit', (code, sig) => { clearTimeout(killer); log('meta', `exit code=${code} signal=${sig}`); out.end(); });

if (initialize) {
  send({ type: 'control_request', request_id: 'req_init_1', request: { subtype: 'initialize' } });
  steps.unshift({ raw: null });
  stepIdx = 1;
  steps[0].wait = true;
} else {
  next();
}
