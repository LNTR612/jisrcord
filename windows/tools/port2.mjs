#!/usr/bin/env node
// Builds Equicord-2's own plugins for Jisr. They run on src/equicord.js.
//   node tools/port2.mjs --equicord2 <checkout> --out <dir> [--only a,b]
import fs from 'node:fs'; import path from 'node:path'; import vm from 'node:vm'; import { parseArgs } from 'node:util'; import { build } from 'esbuild';
const { values: opt } = parseArgs({ options: { equicord2: { type: 'string' }, out: { type: 'string', default: 'dist/equicord2' }, only: { type: 'string' } } });
const root = path.resolve(opt.equicord2, 'plugins'), wanted = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, 'equicord2.json')));
const kebab = s => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1-$2').toLowerCase();
const list = opt.only ? opt.only.split(',').map(d => [d, wanted[d] ?? {}]) : Object.entries(wanted);
// The plugin's list of every contributor is only needed to read who wrote it
const nobody = { name: 'nobody', setup(b) { b.onLoad({ filter: /shared\/utils\/constants\.ts$/ }, a => ({ loader: 'ts', contents: fs.readFileSync(a.path, 'utf8').replace(/export const (Devs|EquicordDevs)\b[^=]*= [^]*?\n\}[^;]*;/g, 'export const $1: any = /* @__PURE__ */ new Proxy({}, { get: () => ({ name: "" }) });') })); } };
const bundle = async (dir, small) => (await build({ entryPoints: [path.join(root, dir, 'index.ts')], bundle: true, write: false, format: 'iife', target: 'es2023', charset: 'utf8', legalComments: 'none', minifySyntax: true, logLevel: 'silent', alias: { '@api': path.join(root, 'shared/api'), '@utils': path.join(root, 'shared/utils') }, plugins: small ? [nobody] : [] })).outputFiles[0].text;
/** Runs it once on nothing, to read what it passes to definePlugin. */
function read(code) {
  let found; const noop = () => noop, deep = new Proxy(noop, { get: (_, k) => typeof k === 'symbol' || k === 'then' ? undefined : deep, apply: () => deep });
  const stub = new Proxy({ OptionType: {}, definePlugin: p => (found = p), definePluginSettings: def => ({ def, store: {}, plain: {}, withPrivateSettings() { return this; } }) }, { get: (t, k) => k in t ? t[k] : deep });
  vm.runInNewContext(code, { equicord: stub, console, setTimeout: noop, setInterval: noop, clearTimeout: noop, clearInterval: noop, fetch: noop, URL, URLSearchParams, TextEncoder, TextDecoder, atob, btoa }, { timeout: 2000 });
  return found;
}
fs.mkdirSync(opt.out, { recursive: true });
const failed = []; let good = 0;
await Promise.all(list.map(async ([dir, more]) => {
  try {
    const p = read(await bundle(dir)), built = await bundle(dir, true), id = more.id ?? kebab(p.name);
    // What is too slow for an account in hundreds of servers
    let code = built; for (const [from, to] of more.change ?? []) { if (code.split(from).length !== 2) throw new Error(`no longer there once: ${from}`); code = code.replace(from, () => to); }
    // The wrappers around calls nobody makes are dropped, so what is left is what it uses
    // All of its own files, for some do their asking outside index.ts
    const source = fs.readdirSync(path.join(root, dir), { recursive: true }).filter(f => /\.ts$/.test(f)).map(f => fs.readFileSync(path.join(root, dir, f), 'utf8')).join('\n'), has = re => re.test(source);
    const uses = { ready: has(/addGatewayInterceptor\(\s*"READY"/), profile: has(/stores\.profile|UserProfileStore/), history: has(/[mM]essage(Decoration|Accessory)|MessageStore|updateMessage|[mM]essagePopoverButton|getContextMessage/), send: has(/addMessagePre(Send|Edit)Listener/), requests: has(/onBeforeRequest\(/), presence: has(/PresenceStore/) };
    const permissions = ['gateway', ...(p.onBeforeMessageSend || p.onBeforeMessageEdit || uses.send ? ['messages'] : []), ...(p.onBeforeRestRequest || uses.requests ? ['requests'] : []), ...(has(/RestAPI|openInviteModal|getContextMessage|[uU]serSetting|stores\.profile|UserProfileStore/) || p.commands ? ['rest'] : []), ...(has(/\bfetch\(/) ? ['fetch'] : [])];
    const used = Object.fromEntries(Object.entries(uses).filter(([, v]) => v));
    const head = [['version', '2.0.0'], ['license', 'GPL-3.0-or-later'], ['default', 'off'], ['runtime', 'equicord'], ['permissions', permissions.join(' ')]].map(([k, v]) => `// @${k} ${v}\n`).join('');
    const arabic = more.ar ? `${more.ar} · ` : '';
    fs.writeFileSync(path.join(opt.out, id + '.js'), head + `${more.before ? `// Takes over what the version before this one kept\n${more.before}\n` : ''}globalThis.__uses = ${JSON.stringify(used)};\n` + code);
    fs.writeFileSync(path.join(opt.out, id + '.json'), JSON.stringify({ name: p.name, description: arabic + p.description.replace(/\s+/g, ' '), authors: p.authors.map(a => ({ name: a.name, ...(/^\d{15,20}$/.test(String(a.id ?? '')) && { id: String(a.id) }) })), github: `https://github.com/Equicord/Equicord-2/tree/main/plugins/${dir}` }, null, 2) + '\n');
    good++;
  } catch (e) { failed.push(`${dir}: ${e.errors?.[0]?.text ?? e.message}`); }
}));
for (const f of failed) console.error('left out ' + f);
console.log(`${good} of ${list.length} built`);
if (good < list.length * 0.8) process.exit(1);
