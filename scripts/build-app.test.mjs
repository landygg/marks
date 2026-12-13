// Runs build-app.sh in a scratch copy with cargo, rustc, pnpm, codesign and build-appex.sh stubbed, and
// checks the tauri build arguments, the CLI left for the bundle and the bundle path it verifies.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./build-app.sh', import.meta.url));
const EXEC = 0o755;
const HOST = 'aarch64-apple-darwin';
// `cargo build … --target <triple>`: leaves the binary where cargo would.
const CARGO = `#!/bin/sh
for triple; do :; done
mkdir -p "target/$triple/release"
echo "CARGO $*" | tee "target/$triple/release/marks"
`;

function run(...args) {
  const root = mkdtempSync(join(tmpdir(), 'build-app-'));
  const scripts = join(root, 'scripts');
  const bin = join(root, 'bin');
  mkdirSync(scripts);
  mkdirSync(bin);
  copyFileSync(SCRIPT, join(scripts, 'build-app.sh'));
  const stubs = {
    [join(scripts, 'build-appex.sh')]: '#!/bin/sh\nexit 0\n',
    [join(bin, 'cargo')]: CARGO,
    [join(bin, 'rustc')]: `#!/bin/sh\necho "host: ${HOST}"\n`,
    [join(bin, 'pnpm')]: '#!/bin/sh\necho "PNPM $*"\n',
    [join(bin, 'codesign')]: '#!/bin/sh\necho "CODESIGN $*"\n',
  };
  for (const [path, body] of Object.entries(stubs)) writeFileSync(path, body);
  for (const path of [join(scripts, 'build-app.sh'), ...Object.keys(stubs)]) chmodSync(path, EXEC);
  const out = spawnSync(join(scripts, 'build-app.sh'), args, {
    env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, APPLE_SIGNING_IDENTITY: 'test' },
    encoding: 'utf8',
  });
  const line = (prefix) => out.stdout.split('\n').find((l) => l.startsWith(prefix));
  return {
    status: out.status,
    cargo: line('CARGO '),
    pnpm: line('PNPM '),
    codesign: line('CODESIGN '),
    sidecar: out.status === 0 ? readdirSync(join(root, 'target', 'sidecar')) : [],
  };
}

const cargoBuild = (triple) => `CARGO build --release --locked -p marks-cli --target ${triple}`;
const CONFIG = '{"bundle":{"createUpdaterArtifacts":true}}';

test('flags before the passthrough', () => {
  const r = run('--target', 'aarch64-apple-darwin', '--dmg', '--config', CONFIG);
  assert.equal(r.status, 0);
  assert.equal(
    r.pnpm,
    `PNPM --dir apps/desktop tauri build --bundles app,dmg --config src-tauri/tauri.release.conf.json --target aarch64-apple-darwin --config ${CONFIG}`,
  );
  assert.equal(r.cargo, cargoBuild('aarch64-apple-darwin'));
  assert.deepEqual(r.sidecar, ['marks-aarch64-apple-darwin']);
  assert.match(r.codesign, / target\/aarch64-apple-darwin\/release\/bundle\/macos\/marks\.app$/);
});

test('flags after the passthrough are still ours', () => {
  const r = run('--config', CONFIG, '--dmg', '--target', 'x86_64-apple-darwin');
  assert.equal(r.status, 0);
  assert.equal(
    r.pnpm,
    `PNPM --dir apps/desktop tauri build --bundles app,dmg --config src-tauri/tauri.release.conf.json --target x86_64-apple-darwin --config ${CONFIG}`,
  );
  assert.equal(r.cargo, cargoBuild('x86_64-apple-darwin'));
  assert.deepEqual(r.sidecar, ['marks-x86_64-apple-darwin']);
  assert.match(r.codesign, / target\/x86_64-apple-darwin\/release\/bundle\/macos\/marks\.app$/);
});

test('no arguments builds the app for this machine', () => {
  const r = run();
  assert.equal(r.status, 0);
  assert.equal(r.pnpm, 'PNPM --dir apps/desktop tauri build --bundles app --config src-tauri/tauri.release.conf.json');
  assert.equal(r.cargo, cargoBuild(HOST));
  assert.deepEqual(r.sidecar, [`marks-${HOST}`]);
  assert.match(r.codesign, / target\/release\/bundle\/macos\/marks\.app$/);
});

test('--target without a triple fails before building', () => {
  const r = run('--target');
  assert.notEqual(r.status, 0);
  assert.equal(r.pnpm, undefined);
});
