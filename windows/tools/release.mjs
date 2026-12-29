#!/usr/bin/env node
// Collects what a release needs into dist/release: the program, its libraries, the plugins, and their checksums.
// Takes the Linux build from target/, the Windows one from target/windows/, or whichever of them is there.
import fs from 'node:fs'; import path from 'node:path'; import crypto from 'node:crypto';
const root = path.join(import.meta.dirname, '..'), out = path.join(root, 'dist/release'), at = (...p) => path.join(root, ...p);
const LINUX = { jisr: at('target/release/jisr'), 'libjisr.so': at('target/libjisr.so'), 'libjisr-pages.so': at('target/libjisr-pages.so'), 'libjisr-looks.so': at('target/libjisr-looks.so') };
const WINDOWS = Object.fromEntries(['jisr.exe', 'jisr.dll', 'jisr-pages.dll'].map(f => [f, at('target/windows', f)]));
const builds = [LINUX, WINDOWS].filter(files => Object.values(files).some(fs.existsSync));
if (!builds.length) throw new Error('nothing is built yet');
fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out, { recursive: true });
const pack = {};
for (const dir of ['plugins', 'dist/equicord', 'dist/equicord2', '../featherlight']) for (const f of fs.readdirSync(at(dir)).filter(f => f.endsWith('.js')).sort()) { const file = at(dir, f), info = file + 'on'; pack[f.slice(0, -3)] = { code: fs.readFileSync(file, 'utf8'), ...(fs.existsSync(info) && { info: fs.readFileSync(info, 'utf8') }) }; }
fs.writeFileSync(path.join(out, 'plugins.json'), JSON.stringify(pack));
// The libraries plugins run inside Phoenix
const folder = (dir, end) => fs.existsSync(dir) ? Object.fromEntries(fs.readdirSync(dir).filter(f => f.endsWith(end)).sort().map(f => [f, path.join(dir, f)])) : {};
Object.assign(LINUX, folder(at('target/native'), '.so')); Object.assign(WINDOWS, folder(at('target/windows/native'), '.dll'));
// One that does not know where it came from is never updated again
for (const f of ['jisr', 'jisr.exe']) { const file = { ...LINUX, ...WINDOWS }[f]; if (fs.existsSync(file) && !fs.readFileSync(file).includes(process.env.JISR_REPO || 'LNTR612/jisrcord')) throw new Error(`${f} does not know the repository its updates come from`); }
// A half-built system stops here, on the file that is missing
for (const files of builds) for (const [name, from] of Object.entries(files)) fs.copyFileSync(from, path.join(out, name));
if (builds.includes(LINUX)) fs.copyFileSync(at('install.sh'), path.join(out, 'install.sh'));
if (builds.includes(WINDOWS)) fs.copyFileSync(at('target/windows/jisr-installer.exe'), path.join(out, 'jisr-installer.exe'));
const version = /^version = "(.+)"/m.exec(fs.readFileSync(at('Cargo.toml'), 'utf8'))[1];
// The number stays at 0.9.0 and updates go by `built`. Up to 0.9.22 Jisr went by the number, so the developers' release
// says a higher one to it; the public one never had those
const said = (process.env.JISR_REPO || 'LNTR612/jisrcord').endsWith('-bin') ? '0.9.23' : version;
const sha256 = Object.fromEntries([...builds.flatMap(Object.keys), 'plugins.json'].map(f => [f, crypto.createHash('sha256').update(fs.readFileSync(path.join(out, f))).digest('hex')]));
fs.writeFileSync(path.join(out, 'release.json'), JSON.stringify({ version: said, program: version, built: Math.floor(Date.now() / 1000), sha256 }, null, 1));
console.log(`${out}: Jisr ${version} for ${builds.map(b => b === LINUX ? 'Linux' : 'Windows').join(' and ')}, ${Object.keys(pack).length} plugins`);
