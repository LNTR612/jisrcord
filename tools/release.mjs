#!/usr/bin/env node
// Collects what a release needs into dist/release: the program, its library, the plugins, and their checksums.
import fs from 'node:fs'; import path from 'node:path'; import crypto from 'node:crypto';
const root = path.join(import.meta.dirname, '..'), out = path.join(root, 'dist/release');
fs.mkdirSync(out, { recursive: true });
const pack = {};
for (const dir of ['plugins', 'dist/equicord']) for (const f of fs.readdirSync(path.join(root, dir)).filter(f => f.endsWith('.js')).sort()) { const at = path.join(root, dir, f), info = at + 'on'; pack[f.slice(0, -3)] = { code: fs.readFileSync(at, 'utf8'), info: fs.existsSync(info) ? fs.readFileSync(info, 'utf8') : null }; }
fs.writeFileSync(path.join(out, 'plugins.json'), JSON.stringify(pack));
fs.copyFileSync(path.join(root, 'target/release/jisr'), path.join(out, 'jisr')); for (const f of ['libjisr.so', 'libjisr-pages.so']) fs.copyFileSync(path.join(root, 'target', f), path.join(out, f));
fs.copyFileSync(path.join(root, 'install.sh'), path.join(out, 'install.sh'));
const version = /^version = "(.+)"/m.exec(fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];
const sha256 = Object.fromEntries(['jisr', 'libjisr.so', 'libjisr-pages.so', 'plugins.json'].map(f => [f, crypto.createHash('sha256').update(fs.readFileSync(path.join(out, f))).digest('hex')]));
fs.writeFileSync(path.join(out, 'release.json'), JSON.stringify({ version, sha256 }, null, 1));
console.log(`${out}: Jisr ${version}, ${Object.keys(pack).length} plugins`);
