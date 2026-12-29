// Programs Phoenix opens must not inherit Jisr's proxy, and get back what they had.
import test from 'node:test'; import assert from 'node:assert/strict'; import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { execFileSync, spawn } from 'node:child_process'; import { start, until, sleep, windows, FILES } from './harness.mjs';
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

test('started right after closing, it still goes through Jisr', async () => { const j = await start(); try { const next = await j.again(); const proxy = e => e.JISR_PROXY ?? e.HTTPS_PROXY ?? ''; assert.match(proxy(next), /127\.0\.0\.1:\d/); assert.notEqual(proxy(next), proxy(j.env)); try { process.kill(next.pid); } catch {} } finally { await j.stop(); } });

test('the restart button comes with a change that needs it, and restarts Discord', async () => {
  const heavy = windows ? 'heavy' : 'no-mosaic', j = await start({ plugins: windows ? ['unindent'] : ['no-mosaic', 'unindent'], extra: windows ? { heavy: '// @version 1\n// @restart\njisr.plugin({});' } : {} }); let next; const proxy = e => e.JISR_PROXY ?? e.HTTPS_PROXY;
  try {
    const wants = async () => (await j.panel('state')).restart, toggle = (id, on) => j.panel('toggle', { id, on });
    assert.equal(await wants(), false); await toggle('unindent', false); assert.equal(await wants(), false, 'one that applies at once');
    await toggle(heavy, false); assert.equal(await wants(), true); await toggle(heavy, true); assert.equal(await wants(), false, 'put back');
    await toggle(heavy, false); fs.rmSync(j.at('env.json')); await j.panel('restart', {});
    next = await until('Discord again', () => fs.existsSync(j.at('env.json')) && JSON.parse(fs.readFileSync(j.at('env.json'))), 12000);
    assert.notEqual(next.pid, j.env.pid); assert.throws(() => process.kill(j.env.pid, 0)); assert.notEqual(proxy(next), proxy(j.env)); if (!windows) assert.equal(j.child.exitCode, null);
    const now = JSON.parse(fs.readFileSync(j.at(windows ? 'data/jisr/run/panel.json' : 'run/jisr/panel.json'))); if (!windows) assert.equal(now.pid, j.child.pid, 'the same program');
    const state = await (await fetch(`http://127.0.0.1:${now.port}/api/state`, { headers: { 'x-jisr-key': now.key } })).json(); assert.equal(state.restart, false); assert.equal(state.plugins.find(p => p.id === heavy).on, false);
  } finally { try { process.kill(next.pid); } catch {} await j.stop(); }
});

test('another Discord is closed only when the user says so', { skip: windows && 'it asks with a window of its own there' }, async () => {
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

test('opened right after closing one that was updated while it ran, it keeps what Discord connects with', { skip: !windows }, async () => {
  let next, now; const j = await start({ installed: true }), bin = j.at('data/jisr/bin', FILES[0]), old = JSON.parse(fs.readFileSync(j.at('data/jisr/run/panel.json'))).pid;
  try {
    fs.renameSync(bin, bin + '.old'); fs.copyFileSync(bin + '.old', bin); next = await j.again(true);
    await until('the old one ended', () => { try { process.kill(old, 0); return false; } catch { return true; } }, 12000); await sleep(200);
    assert.ok(fs.existsSync(j.at('data/jisr/run/panel.json')), 'the old one took it away'); now = JSON.parse(fs.readFileSync(j.at('data/jisr/run/panel.json'))); assert.notEqual(now.pid, old); assert.ok(fs.existsSync(j.at('data/jisr/run/trust.pem')), 'Discord cannot connect without it');
  } finally { if (next) process.kill(next.pid); await sleep(5000); await j.stop(); }
});
test('the icon beside the clock closes Discord and Jisr, and Open leaves both running', { skip: !windows }, async () => {
  process.env.JISR_TEST_TRAY = '1'; let j; try { j = await start({ installed: true, plugins: ['silent-typing', 'unindent'] }); } finally { delete process.env.JISR_TEST_TRAY; }
  const code = `Add-Type 'using System; using System.Runtime.InteropServices; public class W { [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w, out uint p); [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr w, int i); [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b); }'
    $at = [IntPtr]::Zero; while (($at = [W]::FindWindowExW([IntPtr]::Zero, $at, 'JisrTray', [NullString]::Value)) -ne [IntPtr]::Zero) { $p = 0; [void][W]::GetWindowThreadProcessId($at, [ref]$p); if ($p -eq ${j.child.pid}) { [void][W]::PostMessageW($at, 0x111, [IntPtr]PICK, [IntPtr]::Zero); if ([W]::GetWindowLongW($at, -20) -band 0x80) { 'found' } else { 'it takes a place in the taskbar' } } }`;
  const pick = n => execFileSync('powershell', ['-NoProfile', '-Command', code.replace('PICK', n)]).toString().trim(), open = pid => { try { process.kill(pid, 0); return true; } catch { return false; } };
  try {
    await j.gateway(); assert.equal(pick(1), 'found'); const second = () => execFileSync('powershell', ['-NoProfile', '-Command', `$all = Get-CimInstance Win32_Process; foreach ($p in $all) { if ($p.ExecutablePath -eq '${fs.realpathSync.native(j.at('data/jisr/bin', FILES[0]))}' -and $p.ProcessId -ne ${j.child.pid}) { $p.ProcessId; ($all | Where-Object ParentProcessId -eq $p.ProcessId).ProcessId } }`]).toString().trim().split(/\s+/).filter(Boolean).map(Number);
    // The pretend Phoenix stays open where the real one shows the first and ends
    const more = await until('Open went to Discord', () => { const all = second(); return all.length > 1 && all; }, 15000); assert.ok(open(j.env.pid) && open(j.child.pid), 'Open closed something'); more.reverse().forEach(pid => { try { process.kill(pid); } catch {} });
    const on = async () => (await j.panel('state')).plugins.filter(p => p.on).map(p => p.id).sort().join(), had = await on(); assert.match(had, /silent-typing,unindent/);
    assert.equal(pick(4), 'found'); await until('all are off', async () => await on() === ''); assert.equal(pick(4), 'found'); await until('the same ones are back', async () => await on() === had);
    assert.equal(pick(3), 'found'); await until('Discord closed', () => !open(j.env.pid)); await until('Jisr ended', () => j.child.exitCode !== null, 15000); assert.equal(pick(1), '', 'the icon is gone');
  } finally { await j.stop(); }
});

test('the stereo microphone has the settings of Phoenix Stereo, and Discord hears them when it starts', async () => {
  const j = await start({ config: { stereo: true } });
  try {
    assert.equal(j.env.JISR_STEREO_HOW, '448000 1'); const set = (key, value) => j.panel('option', { key, value }), now = () => j.panel('state');
    let s = await now(); assert.deepEqual([s.stereo_bitrate, s.stereo_raw, s.stereo_status, s.restart], [448, true, '', false]);
    await set('stereo_bitrate', '510'); s = await now(); assert.deepEqual([s.stereo_bitrate, s.restart], [510, true]); await set('stereo_bitrate', '9999'); assert.equal((await now()).stereo_bitrate, 510, 'only one of the choices');
    await set('stereo_bitrate', '448'); assert.equal((await now()).restart, false, 'put back'); await set('stereo_raw', false); s = await now(); assert.deepEqual([s.stereo_raw, s.restart], [false, true]);
    fs.writeFileSync(j.env.JISR_STEREO_SAID, 'on, 448 kbps'); assert.equal((await now()).stereo_status, 'on, 448 kbps');
  } finally { await j.stop(); }
});
