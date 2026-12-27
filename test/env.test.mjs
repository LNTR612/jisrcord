// Programs Phoenix opens must not inherit Jisr's proxy, and get back what they had.
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { execFileSync } from 'node:child_process'; import { start, windows } from './harness.mjs';
test('Phoenix gets Jisr as its system proxy, and programs it opens hear nothing of Jisr', { skip: !windows }, async () => {
  const j = await start({ installed: true });
  try {
    assert.equal(j.env.systemProxy, j.env.JISR_PROXY); assert.match(j.env.systemProxy, /^127\.0\.0\.1:\d+$/); assert.match(j.output(), /jisr gateway: on/);
    const child = fs.readFileSync(j.at('env.json.child'), 'utf8'); assert.match(child, /^PATH=/mi); assert.ok(!/^JISR_(PROXY|CA|LOAD|RUN|STEREO|UI)/mi.test(child));
  } finally { await j.stop(); }
});
test('the environment of programs Phoenix opens', { skip: windows }, () => {
  const root = path.join(import.meta.dirname, '..'), dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jisr-env-')), at = (...p) => path.join(dir, ...p);
  try {
    fs.mkdirSync(at('bin')); fs.writeFileSync(at('p.c'), `#include <spawn.h>\n#include <sys/wait.h>\n#include <unistd.h>\nextern char **environ;
      int main(int n, char **a) { if (n > 2) { execvp(a[1], a + 1); return 1; } char *v[] = {a[1], 0}; pid_t p; if (posix_spawnp(&p, a[1], 0, 0, v, environ)) return 1; waitpid(p, 0, 0); return 0; }`);
    execFileSync('cc', ['-o', at('bin/discord-phoenix'), at('p.c')]); fs.copyFileSync('/usr/bin/env', at('bin/helper')); fs.chmodSync(at('bin/helper'), 0o755);
    const env = { PATH: process.env.PATH, HTTPS_PROXY: 'jisr', https_proxy: 'jisr', JISR_KEEP_https_proxy: 'mine', SSL_CERT_FILE: 'jisr', XDG_CURRENT_DESKTOP: 'Jisr', JISR_KEEP_XDG_CURRENT_DESKTOP: 'GNOME', JISR_RUN: '1', LD_PRELOAD: path.join(root, 'target/libjisr.so') };
    const run = (...args) => Object.fromEntries(execFileSync(at('bin/discord-phoenix'), args, { env, encoding: 'utf8' }).trim().split('\n').map(l => l.split(/=(.*)/s).slice(0, 2)));
    for (const args of [['env'], ['env', '--']]) { const { PATH, ...got } = run(...args); assert.deepEqual(got, { https_proxy: 'mine', XDG_CURRENT_DESKTOP: 'GNOME' }); }
    assert.equal(run(at('bin/helper')).HTTPS_PROXY, 'jisr', "Phoenix's own helpers keep it");
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
