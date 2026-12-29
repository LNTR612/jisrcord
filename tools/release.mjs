#!/usr/bin/env node
// Collects what a release needs into dist/release: the program, its library, the plugins, and their checksums.
import fs from 'node:fs'; import path from 'node:path'; import crypto from 'node:crypto'; import os from 'node:os';
const root = path.join(import.meta.dirname, '..'), out = path.join(root, 'dist/release');
// In a repository of its own it is inside, and beside this folder where Windows takes it too
const light = fs.existsSync(path.join(root, 'featherlight')) ? 'featherlight' : '../featherlight';
fs.mkdirSync(out, { recursive: true });
const pack = {};
// Built files name the folders they were built in, for messages when something breaks. Whose computer that was is nobody's business
const bare = code => code.replace(/(?:\.\.\/)+(?:tmp|home)\/\S*?\/((?:plugins|src)\/)/g, '$1');
const homes = [path.resolve(root, '..'), os.homedir()];
const clean = file => { const bytes = fs.readFileSync(file); for (const home of homes) { const instead = '/jisr'.padEnd(home.length, '_'); for (let at = bytes.indexOf(home); at >= 0; at = bytes.indexOf(home, at + 1)) bytes.write(instead, at, 'latin1'); } fs.writeFileSync(file, bytes); };
for (const dir of ['plugins', 'dist/equicord', 'dist/equicord2', light]) for (const f of fs.readdirSync(path.join(root, dir)).filter(f => f.endsWith('.js')).sort()) { const at = path.join(root, dir, f), info = at + 'on'; pack[f.slice(0, -3)] = { code: bare(fs.readFileSync(at, 'utf8')), info: fs.existsSync(info) ? fs.readFileSync(info, 'utf8') : null }; }
fs.writeFileSync(path.join(out, 'plugins.json'), JSON.stringify(pack));
fs.copyFileSync(path.join(root, 'target/release/jisr'), path.join(out, 'jisr')); for (const f of ['libjisr.so', 'libjisr-pages.so', 'libjisr-looks.so']) fs.copyFileSync(path.join(root, 'target', f), path.join(out, f));
if (!fs.readFileSync(path.join(out, 'jisr')).includes('LNTR612/jisrcord')) throw new Error('jisr does not know the repository its updates come from'); // and would never be updated again
const natives = fs.readdirSync(path.join(root, 'target/native')).filter(f => f.endsWith('.so')).sort(); for (const f of natives) fs.copyFileSync(path.join(root, 'target/native', f), path.join(out, f));
for (const f of fs.readdirSync(out).filter(f => f === 'jisr' || f.endsWith('.so'))) clean(path.join(out, f));
for (const f of fs.readdirSync(out)) for (const part of [os.homedir(), '/tmp/claude']) if (fs.readFileSync(path.join(out, f)).includes(part)) throw new Error(`${f} still names a folder of this computer`);
fs.copyFileSync(path.join(root, 'install.sh'), path.join(out, 'install.sh'));
const version = /^version = "(.+)"/m.exec(fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8'))[1];
const sha256 = Object.fromEntries(['jisr', 'libjisr.so', 'libjisr-pages.so', 'libjisr-looks.so', ...natives, 'plugins.json'].map(f => [f, crypto.createHash('sha256').update(fs.readFileSync(path.join(out, f))).digest('hex')]));
fs.writeFileSync(path.join(out, 'release.json'), JSON.stringify({ version, built: Math.floor(Date.now() / 1000), sha256 }, null, 1));
console.log(`${out}: Jisr ${version}, ${Object.keys(pack).length} plugins`);
