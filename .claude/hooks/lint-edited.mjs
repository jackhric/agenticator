import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

const input = JSON.parse(readFileSync(0, 'utf8'));
const file = input.tool_input?.file_path;
if (typeof file !== 'string' || !existsSync(file)) process.exit(0);

const findUp = (start, name) => {
  for (let dir = start; ; dir = dirname(dir)) {
    if (existsSync(join(dir, name))) return dir;
    if (dir === dirname(dir)) return undefined;
  }
};

const root = findUp(dirname(file), 'pnpm-workspace.yaml');
if (!root) process.exit(0);

let command;
if (/\.(ts|tsx|mts|cts)$/.test(file)) {
  command = ['pnpm', ['exec', 'vp', 'lint', relative(root, file)]];
} else if (file.endsWith('.rs')) {
  const crateDir = findUp(dirname(file), 'Cargo.toml');
  const name =
    crateDir &&
    /^name\s*=\s*"([^"]+)"/m.exec(readFileSync(join(crateDir, 'Cargo.toml'), 'utf8'))?.[1];
  if (!name) process.exit(0);
  command = ['cargo', ['clippy', '--quiet', '-p', name, '--all-targets', '--', '-D', 'warnings']];
} else {
  process.exit(0);
}

const result = spawnSync(command[0], command[1], { cwd: root, encoding: 'utf8' });
if (result.status !== 0) {
  process.stderr.write(`${result.stdout}${result.stderr}`);
  process.exit(2);
}
