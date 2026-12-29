// Starts Jisr on a pretend Discord and acts as Phoenix.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import net from 'node:net'; import tls from 'node:tls'; import zlib from 'node:zlib'; import crypto from 'node:crypto'; import { spawn } from 'node:child_process';
import { discord } from './discord.mjs'; import { Peer } from './wire.mjs';
const root = path.join(import.meta.dirname, '..');
// In a repository of its own it is inside, and beside this folder where Windows takes it too
export const light = fs.existsSync(path.join(root, 'featherlight')) ? 'featherlight' : '../featherlight';
export const sleep = ms => new Promise(r => setTimeout(r, ms));
export async function until(what, get, ms = 6000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(15)) { const v = await get(); if (v) return v; }
  throw new Error('timed out: ' + what);
}
export async function start({ plugins = [], extra = {}, storage = {}, files = {}, config = {}, installed = false, pages = false, looks = false, crash = false, bin = process.env.JISR ?? path.join(root, 'target/mock/debug/jisr') } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'jisr-test-'));
  const at = (...p) => path.join(dir, ...p);
  for (const d of ['config/jisr/plugins', 'data/jisr/plugins', 'run']) fs.mkdirSync(at(d), { recursive: true });
  fs.chmodSync(at('run'), 0o700);
  const enabled = {};
  for (const id of plugins) { const from = [path.join(root, 'plugins', id), path.join(root, 'dist/equicord', id), path.join(root, 'dist/equicord2', id), path.join(root, light, id)].find(p => fs.existsSync(p + '.js')); for (const ext of ['.js', '.json']) fs.copyFileSync(from + ext, at('data/jisr/plugins', id + ext)); enabled[id] = true; }
  for (const [name, text] of Object.entries(files)) { fs.mkdirSync(path.dirname(at(name)), { recursive: true }); fs.writeFileSync(at(name), text); }
  for (const [id, data] of Object.entries(storage)) { fs.mkdirSync(at('data/jisr/storage'), { recursive: true }); fs.writeFileSync(at('data/jisr/storage', id + '.json'), JSON.stringify(data)); }
  for (const [id, code] of Object.entries(extra)) { fs.writeFileSync(at('config/jisr/plugins', id + '.js'), code); enabled[id] = true; }
  fs.writeFileSync(at('config/jisr/config.json'), JSON.stringify({ phoenix: path.join(root, 'test/fake-phoenix.mjs'), prefix: '//', auto_update: false, stereo: false, enabled, allowed: Object.fromEntries([['mono-voices', 'mono_voices'], ['featherlight', 'featherlight'], ['voice-replay', 'voice_replay']].map(([id, lib]) => [id, [`native lib${lib}.so`]])), ...config }));
  if (installed) { fs.mkdirSync(at('data/jisr/bin'), { recursive: true }); fs.copyFileSync(bin, at('data/jisr/bin/jisr')); bin = at('data/jisr/bin/jisr'); if (pages) { fs.mkdirSync(at('data/jisr/native')); for (const f of ['mono_voices', 'featherlight', 'voice_replay']) fs.writeFileSync(at('data/jisr/native', `lib${f}.so`), ''); } if (looks) fs.writeFileSync(at('data/jisr/bin/libjisr-looks.so'), ''); if (pages) fs.writeFileSync(at('data/jisr/bin/libjisr-pages.so'), ''); }
  const server = await discord().listen();
  fs.mkdirSync(at('bin'));
  const surroundings = { PATH: `${at(crash ? 'bin/crash' : 'bin')}:${at('bin')}:${process.env.PATH}`, HOME: dir, XDG_CONFIG_HOME: at('config'), XDG_DATA_HOME: at('data'), XDG_RUNTIME_DIR: at('run'), JISR_TEST_UPSTREAM: server.address, JISR_TEST_ENV: at('env.json'), ...(process.env.JISR_TEST_GH && { JISR_TEST_GH: process.env.JISR_TEST_GH }) };
  const child = spawn(bin, ['--hello'], { env: surroundings });
  /** Closes Phoenix and starts Jisr again at once. Answers what the new Phoenix got. That Jisr is ended soon after, unless `keep`. */
  const again = async keep => { fs.rmSync(at('env.json')); process.kill(JSON.parse(first).pid); const next = spawn(bin, [], { env: surroundings }); try { return await until('Phoenix started again', () => fs.existsSync(at('env.json')) && JSON.parse(fs.readFileSync(at('env.json'))), 12000).then(fresh => (env.pid = fresh.pid, fresh)); } finally { if (!keep) setTimeout(() => next.kill('SIGTERM'), 300); } };
  // Notifications are recorded, not shown on the screen of whoever runs the tests
  fs.writeFileSync(at('bin/notify-send'), `#!/bin/sh\nshift 2\necho "$@" >> ${at('toasts')}\n`, { mode: 0o755 });
  fs.writeFileSync(at('bin/xdg-open'), `#!/bin/sh\necho "$@" >> ${at('opened')}\n`, { mode: 0o755 });
  let output = ''; child.stderr.on('data', d => (output += d)); child.stdout.on('data', d => (output += d));
  const env = await until('Phoenix was started', () => fs.existsSync(at('env.json')) && JSON.parse(fs.readFileSync(at('env.json'))));
  const first = JSON.stringify(env);
  const proxy = new URL(env.HTTPS_PROXY), ca = fs.readFileSync(env.SSL_CERT_FILE, 'utf8').match(/-----BEGIN[^]*?END CERTIFICATE-----/g).at(-1);
  const connect = target => new Promise((ok, no) => {
    const s = net.connect(proxy.port, proxy.hostname, () => s.write(`CONNECT ${target} HTTP/1.1\r\nHost: ${target}\r\n\r\n`));
    s.once('data', d => /^HTTP\/1.1 200/.test(d) ? ok(s) : no(new Error(d.toString().split('\r\n')[0]))); s.on('error', no);
  });
  const secure = async host => { const s = await connect(host + ':443'); return new Promise((ok, no) => { const t = tls.connect({ socket: s, servername: host, ca: [ca] }, () => ok(t)); t.on('error', no); }); };
  const api = async (method, url, body, headers = {}) => {
    const t = await secure('discord.com'), data = body === undefined ? '' : JSON.stringify(body);
    t.write(`${method} /api/v9${url} HTTP/1.1\r\nHost: discord.com\r\nConnection: close\r\nAuthorization: ${headers.authorization ?? 'secret-token'}\r\nUser-Agent: Phoenix\r\n${Object.entries(headers).filter(([k]) => k !== 'authorization').map(([k, v]) => `${k}: ${v}\r\n`).join('')}${data ? `Content-Type: application/json\r\nContent-Length: ${Buffer.byteLength(data)}\r\n` : ''}\r\n${data}`);
    let out = ''; for await (const c of t) out += c;
    const [head, ...rest] = out.split('\r\n\r\n'); let text = rest.join('\r\n\r\n');
    if (/transfer-encoding: chunked/i.test(head)) text = text.replace(/(^|\r\n)[0-9a-f]+\r\n/gi, '').replace(/\r\n$/, '');
    return { status: +head.split(' ')[1], text, json: () => JSON.parse(text) };
  };
  /** Any address of a host Jisr answers for, as Phoenix loads a picture. */
  const load = async (host, url) => { const t = await secure(host); t.write(`GET ${url} HTTP/1.1\r\nHost: ${host}\r\nConnection: close\r\n\r\n`); const all = []; for await (const c of t) all.push(c); const out = Buffer.concat(all), at = out.indexOf('\r\n\r\n'); return { head: out.subarray(0, at).toString(), body: out.subarray(at + 4) }; };
  const ws = async (host, url) => {
    const t = await secure(host), key = crypto.randomBytes(16).toString('base64');
    t.write(`GET ${url} HTTP/1.1\r\nHost: ${host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Extensions: permessage-deflate\r\nSec-WebSocket-Key: ${key}\r\nOrigin: https://discord.com\r\n\r\n`);
    const head = await new Promise((ok, no) => { let b = Buffer.alloc(0); const on = d => { b = Buffer.concat([b, d]); const i = b.indexOf('\r\n\r\n'); if (i < 0) return; t.off('data', on); /^HTTP\/1.1 101/.test(b) ? ok(b.subarray(i + 4)) : no(new Error(b.toString())); }; t.on('data', on); });
    return new Peer(t, { masked: true, head });
  };
  const gateway = async (compress = 'zstd-stream', token = 'secret-token', ms = undefined) => {
    const peer = await ws('gateway.discord.gg', `/?v=9&encoding=json${compress ? `&compress=${compress}` : ''}`);
    const unzip = compress === 'zstd-stream' ? zlib.createZstdDecompress() : compress ? zlib.createInflate() : null;
    const events = []; let held = '', last = 0;
    // Phoenix skips an event whose number it already had
    const take = text => { held += text; if (held.endsWith('}')) try { const m = JSON.parse(held); held = ''; if (m.op === 0 && m.s != null) { if (m.s <= last) return; last = m.s; } events.push(m); } catch {} };
    unzip?.on('data', d => take(d)); peer.onmessage = d => unzip ? unzip.write(d) : take(d);
    peer.json = o => peer.write(JSON.stringify(o), 1); peer.events = events;
    peer.wait = (t, test = () => true, ms) => until(`event ${t}`, () => events.find(e => e.t === t && test(e.d)), ms);
    await until('HELLO', () => events.find(e => e.op === 10));
    peer.json({ op: 2, d: { token } }); await peer.wait('READY_SUPPLEMENTAL', undefined, ms);
    peer.server = server.gateways.at(-1); return peer;
  };
  const saved = JSON.parse(fs.readFileSync(at('run/jisr/panel.json')));
  const panel = async (route, body, key = saved.key) => { const r = await fetch(`http://127.0.0.1:${saved.port}/api/${route}`, { method: body ? 'POST' : 'GET', headers: { 'x-jisr-key': key }, body: body && JSON.stringify(body) }); return { status: r.status, ...(await r.json()) }; };
  /** Discord's own note of who is in front of its account switcher. */
  const front = id => { fs.mkdirSync(at('data/discord-phoenix'), { recursive: true }); fs.writeFileSync(at('data/discord-phoenix/device_prefs.json'), JSON.stringify({ 'desktop.main_account': id, other: 1 })); };
  const stop = async () => { try { process.kill(env.pid); } catch {} child.kill('SIGTERM'); server.close(); await sleep(50); fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 50 }); };
  return { front, again, dir, at, env, server, child, connect, api, load, ws, gateway, panel, saved, stop, output: () => output, toasts: () => fs.existsSync(at('toasts')) ? fs.readFileSync(at('toasts'), 'utf8').split('\n').filter(l => !/Jisr/.test(l)).join('\n') : '' };
}
