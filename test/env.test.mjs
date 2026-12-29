// Programs Phoenix opens must not inherit Jisr's proxy, and get back what they had.
import { start, until, sleep } from './harness.mjs';
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { execFileSync, spawn } from 'node:child_process';
test('the environment of programs Phoenix opens', () => {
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

test('started right after closing, it still goes through Jisr', async () => { const j = await start(); try { const next = await j.again(); assert.match(next.HTTPS_PROXY ?? '', /^http:\/\/127/); assert.notEqual(next.HTTPS_PROXY, j.env.HTTPS_PROXY); try { process.kill(next.pid); } catch {} } finally { await j.stop(); } });

test('the restart button comes with a change that needs it, and restarts Discord', async () => {
  const j = await start({ plugins: ['no-mosaic', 'unindent'] }); let next;
  try {
    const wants = async () => (await j.panel('state')).restart, toggle = (id, on) => j.panel('toggle', { id, on });
    assert.equal(await wants(), false); await toggle('unindent', false); assert.equal(await wants(), false, 'one that applies at once');
    await toggle('no-mosaic', false); assert.equal(await wants(), true); await toggle('no-mosaic', true); assert.equal(await wants(), false, 'put back');
    await toggle('no-mosaic', false); fs.rmSync(j.at('env.json')); await j.panel('restart', {});
    next = await until('Discord again', () => fs.existsSync(j.at('env.json')) && JSON.parse(fs.readFileSync(j.at('env.json'))), 12000);
    assert.notEqual(next.pid, j.env.pid); assert.throws(() => process.kill(j.env.pid, 0)); assert.notEqual(next.HTTPS_PROXY, j.env.HTTPS_PROXY); assert.equal(j.child.exitCode, null);
    const now = JSON.parse(fs.readFileSync(j.at('run/jisr/panel.json'))); assert.equal(now.pid, j.child.pid, 'the same program');
    const state = await (await fetch(`http://127.0.0.1:${now.port}/api/state`, { headers: { 'x-jisr-key': now.key } })).json(); assert.equal(state.restart, false); assert.equal(state.plugins.find(p => p.id === 'no-mosaic').on, false);
  } finally { try { process.kill(next.pid); } catch {} await j.stop(); }
});

test('restarting again and again keeps no memory and no files', async () => {
  const j = await start({ plugins: ['blacklist', 'voice-log', 'message-logger'] }), pid = j.child.pid; let next = j.env, panel = j.saved;
  const now = () => [+/VmRSS:\s+(\d+)/.exec(fs.readFileSync(`/proc/${pid}/status`, 'utf8'))[1] / 1024, fs.readdirSync(`/proc/${pid}/fd`).length, fs.readdirSync(`/proc/${pid}/task`).length];
  const again = async () => { fs.rmSync(j.at('env.json')); await fetch(`http://127.0.0.1:${panel.port}/api/restart`, { method: 'POST', headers: { 'x-jisr-key': panel.key }, body: '{}' }); next = await until('Discord again', () => fs.existsSync(j.at('env.json')) && JSON.parse(fs.readFileSync(j.at('env.json'))), 12000); panel = await until('panel', () => { const p = JSON.parse(fs.readFileSync(j.at('run/jisr/panel.json'))); return p.port !== panel.port && p; }); await sleep(400); };
  try { await sleep(400); await again(); const [memory, files, threads] = now(); for (let i = 0; i < 4; i++) await again(); const [m, f, t] = now(); console.log(`5 restarts: ${memory.toFixed(0)} -> ${m.toFixed(0)} MB, ${files} -> ${f} files, ${threads} -> ${t} threads`); assert.ok(m - memory < 6); assert.ok(f - files <= 1, 'files'); assert.ok(t - threads <= 2, 'threads');
  } finally { try { process.kill(next.pid); } catch {} await j.stop(); }
});

test('another Discord is closed only when the user says so', async () => {
  const j = await start(), other = () => { const p = spawn(process.execPath, ['-e', 'process.title = "discord-phoenix"; setInterval(() => {}, 1000)'], { env: { PATH: process.env.PATH, XDG_RUNTIME_DIR: j.at('run') } }); return p; };
  const gone = p => until('it closed', () => p.exitCode !== null || p.signalCode !== null), say = code => fs.writeFileSync(j.at('bin/zenity'), `#!/bin/sh\necho asked >> ${j.at('asked')}\nexit ${code}\n`, { mode: 0o755 });
  const env = Object.fromEntries(fs.readFileSync(`/proc/${j.child.pid}/environ`, 'utf8').split('\0').filter(Boolean).map(l => l.split(/=(.*)/s).slice(0, 2)));
  let mine, theirs, next;
  try {
    process.kill(j.env.pid); await until('Jisr ended', () => j.child.exitCode !== null, 9000); fs.rmSync(j.at('env.json')); theirs = other(); await until('named', () => /^discord-phoeni/.test(fs.readFileSync(`/proc/${theirs.pid}/comm`, 'utf8')));
    say(1); mine = spawn(j.child.spawnfile, [], { env }); next = await until('handed over', () => fs.existsSync(j.at('env.json')) && JSON.parse(fs.readFileSync(j.at('env.json')))); assert.equal(next.HTTPS_PROXY, undefined); assert.equal(theirs.exitCode ?? theirs.signalCode, null, 'left open'); process.kill(next.pid); await gone(mine); fs.rmSync(j.at('env.json'));
    say(0); mine = spawn(j.child.spawnfile, [], { env }); await gone(theirs); next = await until('Jisr opened', () => fs.existsSync(j.at('env.json')) && JSON.parse(fs.readFileSync(j.at('env.json')))); assert.match(next.HTTPS_PROXY, /^http/); assert.equal(fs.readFileSync(j.at('asked'), 'utf8'), 'asked\nasked\n');
  } finally { for (const p of [next?.pid, theirs?.pid, mine?.pid]) try { p && process.kill(p); } catch {} await j.stop(); }
});

test('the pages hear where themes are, and whether ClientTheme is on', async () => {
  for (const on of [true, false]) {
    const j = await start({ plugins: on ? ['client-theme'] : [], pages: true, installed: true });
    try {
      assert.match(j.env.JISR_THEMES ?? '', /themes$/); assert.equal(j.env.JISR_THEMES_ON ?? null, on ? '1' : null);
    } finally { await j.stop(); }
  }
});

test('opened right after closing one that was updated while it ran, it keeps what Discord connects with', async () => {
  let next, now; const j = await start({ installed: true }), bin = j.at('data/jisr/bin/jisr'), old = JSON.parse(fs.readFileSync(j.at('run/jisr/panel.json'))).pid;
  try {
    fs.renameSync(bin, bin + '.old'); fs.copyFileSync(bin + '.old', bin); next = await j.again(true);
    await until('the old one ended', () => { try { process.kill(old, 0); return false; } catch { return true; } }, 12000); await sleep(200);
    assert.ok(fs.existsSync(j.at('run/jisr/panel.json')), 'the old one took it away'); now = JSON.parse(fs.readFileSync(j.at('run/jisr/panel.json'))); assert.notEqual(now.pid, old); assert.ok(fs.existsSync(j.at('run/jisr/trust.pem')), 'Discord cannot connect without it');
  } finally { if (next) process.kill(next.pid); await sleep(5000); await j.stop(); }
});
