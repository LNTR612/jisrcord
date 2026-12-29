#!/usr/bin/env node
// Lays Jisr's plugins beside Equicord-2's: names, descriptions, authors, and every setting.
//   node tools/compare.mjs --equicord2 <checkout> [--json out.json] [--only id]
import fs from 'node:fs'; import path from 'node:path'; import vm from 'node:vm'; import { parseArgs } from 'node:util'; import { build } from 'esbuild';
const { values: opt } = parseArgs({ options: { equicord2: { type: 'string' }, json: { type: 'string' }, only: { type: 'string' } } });
const here = path.join(import.meta.dirname, '..'), root = path.resolve(opt.equicord2, 'plugins');
export const kebab = s => s.replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1-$2').toLowerCase();
const plain = s => s.toLowerCase().replace(/[^a-z0-9]/g, '');
const noop = () => noop, deep = new Proxy(noop, { get: (_, k) => typeof k === 'symbol' || k === 'then' ? undefined : deep, apply: () => deep, construct: () => deep });
const world = () => ({ console: { log() {}, info() {}, warn() {}, error() {}, debug() {} }, setTimeout: noop, setInterval: noop, clearTimeout: noop, clearInterval: noop, queueMicrotask: noop, fetch: noop, URL, URLSearchParams, TextEncoder, TextDecoder, atob, btoa, structuredClone });
const TYPES = { STRING: 'string', NUMBER: 'number', BIGINT: 'bigint', BOOLEAN: 'boolean', SELECT: 'select', SLIDER: 'slider', CUSTOM: 'custom', COMPONENT: 'component' };
async function theirs(dir) {
  const code = (await build({ entryPoints: [path.join(root, dir, 'index.ts')], bundle: true, write: false, format: 'iife', target: 'es2023', charset: 'utf8', logLevel: 'silent', alias: { '@api': path.join(root, 'shared/api'), '@utils': path.join(root, 'shared/utils') } })).outputFiles[0].text;
  let found, def = {}; const asked = new Set();
  const settings = (d) => { def = d; const s = { def: d, store: deep, plain: deep, withPrivateSettings: () => s, use: () => deep }; return s; };
  const stub = new Proxy({ OptionType: TYPES, definePlugin: p => (found = p), definePluginSettings: settings }, { get: (t, k) => { if (typeof k === 'string') asked.add(k); return k in t ? t[k] : deep; } });
  vm.runInNewContext(code, { ...world(), equicord: stub }, { timeout: 3000 });
  const s = {};
  for (const [k, o] of Object.entries(def)) {
    const d = o.default !== undefined ? o.default : o.options?.find?.(x => x.default)?.value;
    s[k] = { type: o.type, name: o.displayName, description: o.description, default: typeof d === 'bigint' ? String(d) : d, hidden: typeof o.hidden === 'function' ? 'sometimes' : !!o.hidden, options: o.options?.map?.(x => ({ label: x.label, value: x.value })), markers: o.markers, restart: !!o.restartNeeded };
  }
  return { dir, name: found.name, description: String(found.description ?? '').replace(/\s+/g, ' '), authors: (found.authors ?? []).map(a => ({ name: a.name, id: String(a.id ?? '') })), settings: s, parts: Object.keys(found).filter(k => !['name', 'description', 'authors', 'settings', 'tags', 'dependencies', 'start', 'stop'].includes(k)), commands: (found.commands ?? []).map(c => c.name), patches: found.patches, size: fs.statSync(path.join(root, dir, 'index.ts')).size };
}
function ours(file) {
  const code = fs.readFileSync(file, 'utf8'), info = JSON.parse(fs.readFileSync(file + 'on', 'utf8')); let def;
  const ported = /^\/\/ @runtime equicord/m.test(code), built = /dist\/equicord\//.test(file);
  const jisr = new Proxy({ plugin: d => (def = d), settings: deep }, { get: (t, k) => k in t ? t[k] : deep });
  let equicord; if (ported) equicord = new Proxy({ OptionType: TYPES, definePlugin: () => {}, definePluginSettings: d => { def = { settings: d }; const s = { def: d, store: deep, plain: deep, withPrivateSettings: () => s }; return s; } }, { get: (t, k) => k in t ? t[k] : deep });
  let error; try { vm.runInNewContext(code, { ...world(), jisr, equicord }, { timeout: 3000 }); } catch (e) { error = e.message; }
  const s = {};
  for (const [k, o] of Object.entries(def?.settings ?? {})) s[k] = { type: o.type, name: o.title ?? o.displayName ?? o.name, description: o.description, default: o.default, options: o.options?.map?.(x => ({ label: x.label, value: x.value })), min: o.min, max: o.max };
  return { id: path.basename(file, '.js'), how: ported ? 'original' : built ? 'equicord' : 'own', name: info.name, description: info.description, authors: info.authors, based_on: info.based_on, github: info.github, settings: s, error, looks: /^\/\/ @looks (\S+)/m.exec(code)?.[1], native: /^\/\/ @native (\S+)/m.exec(code)?.[1], buttons: (def?.buttons ?? []).map(b => b.place), commands: (def?.commands ?? []).map(c => c.name) };
}
const all = await Promise.all(fs.readdirSync(root).filter(d => fs.existsSync(path.join(root, d, 'index.ts'))).map(d => theirs(d).catch(e => ({ dir: d, name: d, failed: e.message.slice(0, 200), settings: {}, authors: [] }))));
const mine = ['plugins', 'dist/equicord', 'dist/equicord2'].flatMap(d => fs.readdirSync(path.join(here, d)).filter(f => f.endsWith('.js')).map(f => ours(path.join(here, d, f))));
const out = [];
for (const m of mine) {
  const linked = /Equicord-2\/tree\/main\/plugins\/([^/]+)/.exec(m.github ?? '')?.[1], t = all.find(t => t.dir === linked) ?? all.find(t => plain(t.name) === plain(m.name) || plain(t.dir) === plain(m.id) || plain(t.name) === plain(m.id));
  out.push({ id: m.id, mine: m, theirs: t });
}
if (opt.json) fs.writeFileSync(opt.json, JSON.stringify({ pairs: out, rest: all.filter(t => !out.some(p => p.theirs === t)) }, (_, v) => typeof v === "bigint" ? String(v) : v, 1));
const drawn = s => Object.entries(s).filter(([, o]) => o.hidden !== true && !['custom', 'component'].includes(o.type));
let same = 0;
for (const { id, mine: m, theirs: t } of out) {
  if (opt.only && id !== opt.only) continue;
  if (!t) { console.log(`- ${id}: only Jisr's`); continue; }
  const want = drawn(t.settings), have = Object.keys(m.settings), missing = want.filter(([k]) => !have.some(h => plain(h) === plain(k))).map(([k]) => k), extra = have.filter(h => !want.some(([k]) => plain(h) === plain(k)));
  const people = JSON.stringify(t.authors.map(a => a.id).sort()) === JSON.stringify([...(m.authors ?? []), ...(m.based_on ?? [])].map(a => a.id).filter(Boolean).sort());
  const bad = [m.name !== t.name && `name ${m.name} ≠ ${t.name}`, missing.length && `missing ${missing.join(', ')}`, extra.length && `extra ${extra.join(', ')}`, !people && `people ${[...(m.authors ?? []), ...(m.based_on ?? [])].map(a => a.name)} ≠ ${t.authors.map(a => a.name)}`, !m.description.includes(t.description) && 'description'].filter(Boolean);
  if (!bad.length) same++; else console.log(`${id} [${m.how}${m.looks ? ' looks' : ''}] (${have.length}/${want.length} settings): ${bad.join(' | ')}`);
}
console.log(`${same} the same of ${out.filter(p => p.theirs).length} that Equicord-2 has, ${out.filter(p => !p.theirs).length} only here, ${all.length - out.filter(p => p.theirs).length} only there`);
