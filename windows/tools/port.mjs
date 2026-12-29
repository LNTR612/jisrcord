#!/usr/bin/env node
// Turns Equicord and Vencord plugins into Jisr plugins by building their real source against tools/compat.
//   node tools/port.mjs --equicord <checkout> --out <dir>     the ones listed in tools/equicord.json
//   node tools/port.mjs --plugin <folder or file> --out <dir> one of your own
//   node tools/port.mjs --equicord <checkout> --survey         which ones could build at all
import fs from 'node:fs'; import path from 'node:path'; import { parseArgs } from 'node:util'; import { build } from 'esbuild'; import { authors, people } from './people.mjs';
const here = import.meta.dirname, compat = f => path.join(here, 'compat', f + '.js');
const { values: opt } = parseArgs({ options: { equicord: { type: 'string' }, plugin: { type: 'string' }, out: { type: 'string', default: 'dist' }, survey: { type: 'boolean' }, version: { type: 'string', default: '1.0.0' } } });
const MODULES = { '@utils/types': 'types', '@utils/constants': 'constants', '@api/Settings': 'Settings', '@api/MessageEvents': 'MessageEvents', '@api/Commands': 'Commands', '@api/DataStore': 'DataStore', '@api/Notifications': 'Notifications', '@api/Notifications/Notifications': 'Notifications', '@api/index': 'Notifications', '@utils/Logger': 'Logger', '@utils/misc': 'misc', '@utils/guards': 'misc', '@utils/text': 'misc', '@utils/lazy': 'misc', '@utils/discord': 'discord', '@webpack/common': 'webpack', '@vencord/discord-types': 'enums', '@vencord/discord-types/enums': 'enums' };
const UI = /^@components\/|^@api\/(ChatButtons|ContextMenu|Notices|Styles|HeaderBar|MessageAccessories|MessageDecorations|MemberListDecorators|MessagePopover|Badges)|^@utils\/(react|modal|css|margins|clipboard|native)|^react|\.css(\?.*)?$|^file:|^~|^gifenc$|^virtual-merge$/;
const rewrite = ui => ({ name: 'compat', setup(b) {
  if (ui) b.onResolve({ filter: UI }, () => ({ path: path.join(here, 'compat/ui.cjs') }));
  // Names Phoenix has no match for, like React and Menu, are nothing too, but only in plugins listed with "ui"
  if (ui) b.onLoad({ filter: /compat[\\/](webpack|discord|Settings|misc|types|enums|constants|Commands|Notifications|DataStore)\.js$/ }, a => ({ contents: fs.readFileSync(a.path, 'utf8') + ui.map(n => `\nexport { ${n} } from './ui.cjs';`).join(''), loader: 'js' }));
  b.onResolve({ filter: /^@/ }, a => {
    if (a.path === '@jisr/runtime') return { path: compat('runtime') };
    if (ui && !MODULES[a.path]) return { path: path.join(here, 'compat/ui.cjs') };
    if (MODULES[a.path]) return { path: compat(MODULES[a.path]), sideEffects: false };
    return { errors: [{ text: `${a.path} has no counterpart in Phoenix` }] };
  });
  b.onResolve({ filter: /\.(css|png|svg|gif|json5?)(\?.*)?$|^file:|^~|^react/ }, a => ({ errors: [{ text: `${a.path} belongs to Discord's web interface` }] }));
} });
const find = (text, key) => new RegExp(`\\b${key}:\\s*(["'\`])((?:\\\\.|(?!\\1).)*)\\1`).exec(text)?.[2].replace(/\\(["'`])/g, '$1');
function permissions(code) {
  const all = [];
  if (/jisr\.(on|state|emit|send)\b/.test(code)) all.push('gateway');
  if (/\b(preSend|onBeforeMessage)/.test(code)) all.push('messages');
  if (/jisr\.rest\b/.test(code)) all.push('rest');
  if (/\bfetch\(/.test(code)) all.push('fetch');
  return all;
}
const kebab = s => s.replace(/\.(desktop|discordDesktop|web|browser|dev|equibop)$/, '').replace(/([a-z0-9])([A-Z])/g, '$1-$2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1-$2').toLowerCase();
// In "ui" mode, names the shims don't have become nothing; the tests then show whether what is left works
async function port(dir, options = {}) {
  const ui = options.ui ? [] : undefined;
  for (;;) {
    try { return await once(dir, { ...options, ui }); }
    catch (e) {
      const names = (e.errors ?? []).map(x => /No matching export in ".*compat\/\w+\.js" for import "(\w+)"/.exec(x.text)?.[1]).filter(n => n && !ui?.includes(n));
      if (!ui || !names.length) throw e;
      ui.push(...new Set(names));
    }
  }
}
async function once(dir, { id = kebab(path.basename(dir).replace(/\.tsx?$/, '')), source = '', grant, defaults, ui } = {}) {
  const entry = fs.statSync(dir).isFile() ? dir : ['index.tsx', 'index.ts'].map(f => path.join(dir, f)).find(fs.existsSync);
  if (!entry) throw new Error('no index.ts');
  const text = fs.readFileSync(entry, 'utf8');
  const result = await build({ stdin: { contents: `import plugin from ${JSON.stringify(entry)}; import { run } from "@jisr/runtime"; run(plugin, ${!grant || grant.includes('messages')});`, resolveDir: here, loader: 'js' }, bundle: true, write: false, format: 'iife', target: 'es2023', charset: 'utf8', legalComments: 'none', minifySyntax: true, treeShaking: true, plugins: [rewrite(ui)], logLevel: 'silent', tsconfigRaw: { compilerOptions: { verbatimModuleSyntax: false } }, banner: { js: ui ? 'const __noInterface = () => null;' : '' }, define: { IS_DISCORD_DESKTOP: 'false', IS_WEB: 'false', IS_VESKTOP: 'false', IS_EQUIBOP: 'false', IS_DEV: 'false' }, jsx: 'transform', jsxFactory: '__noInterface', jsxFragment: '__noInterface' });
  const code = result.outputFiles[0].text;
  if (!ui && /\b__noInterface\b/.test(code)) throw new Error('draws its own interface');
  if (!ui && /\b(document|window|localStorage|VencordNative|Vencord)\b\s*[.[]/.test(code.replace(/(["'`])(?:\\.|(?!\1).)*\1/g, ''))) throw new Error("uses the web page Discord's old client runs in");
  const by = authors(text, known);
  const head = [['version', opt.version], ['license', 'GPL-3.0-or-later'], ['default', defaults ?? 'off'], ['permissions', (grant ?? permissions(code)).join(' ')]];
  const info = { name: find(text, 'name') ?? id, description: (find(text, 'description') ?? '').replace(/\s+/g, ' '), authors: by.split(', ').filter(Boolean).map(p => { const [name, id] = p.split(':'); return id ? { name, id } : { name }; }), ...(source && { github: source }) };
  return { id, info, code: head.filter(([, v]) => v).map(([k, v]) => `// @${k} ${v}\n`).join('') + code };
}
const save = ({ id, code, info }) => { fs.mkdirSync(opt.out, { recursive: true }); fs.writeFileSync(path.join(opt.out, id + '.js'), code); fs.writeFileSync(path.join(opt.out, id + '.json'), JSON.stringify(info, null, 2) + '\n'); };
const known = opt.equicord ? people(path.resolve(opt.equicord, 'src')) : { Devs: {}, EquicordDevs: {} };
const reason = e => e.errors?.[0] ? `${e.errors[0].text}` : e.message;
if (opt.plugin) { const p = await port(path.resolve(opt.plugin)).catch(e => { console.error(`Can't port this one: ${reason(e)}`); process.exit(1); }); save(p); console.log(`${path.join(opt.out, p.id + '.js')}`); }
else if (opt.equicord) {
  const root = path.resolve(opt.equicord, 'src'), all = ['plugins', 'equicordplugins'].flatMap(b => fs.readdirSync(path.join(root, b)).filter(d => !d.startsWith('_')).map(d => `${b}/${d}`));
  const wanted = JSON.parse(fs.readFileSync(path.join(here, 'equicord.json')));
  const list = opt.survey ? all.map(p => [p, {}]) : Object.entries(wanted), why = {}; let good = 0; const names = [];
  for (const [rel, info] of list) {
    try { const p = await port(path.join(root, rel), { ...info, source: `https://github.com/Equicord/Equicord/tree/main/src/${rel}` }); good++; names.push(rel); if (!opt.survey) save(p); }
    catch (e) { const r = reason(e); (why[r] ??= []).push(rel); }
  }
  if (opt.survey) { console.log(names.join('\n')); console.log('---'); for (const [r, l] of Object.entries(why).sort((a, b) => b[1].length - a[1].length).slice(0, 45)) console.log(l.length, r, l.slice(0, 6).join(' ')); }
  console.log(`${good} of ${list.length} built`);
  // One that stops building after an Equicord update is left out, not fatal; losing many is
  for (const [r, l] of Object.entries(opt.survey ? {} : why)) console.error(`left out ${l.join(', ')}: ${r}`);
  if (!opt.survey && good < list.length * 0.8) process.exit(1);
}
