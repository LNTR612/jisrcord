// Writes PLUGIN-LIST.md: every plugin and what it does. Run tools/get-plugins.sh first, so none is missing.
import fs from 'node:fs'; import path from 'node:path';
const root = path.join(import.meta.dirname, '..'), all = [];
// In a repository of its own it is inside, and beside this folder where Windows takes it too
const light = fs.existsSync(path.join(root, 'featherlight')) ? 'featherlight' : '../featherlight';
for (const dir of ['plugins', 'dist/equicord', 'dist/equicord2', light].map(d => path.join(root, d)).filter(d => fs.existsSync(d)))
  for (const f of fs.readdirSync(dir).filter(f => f.endsWith('.json') && fs.existsSync(path.join(dir, f.slice(0, -2))))) { const p = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')); all.push([p.name ?? f.slice(0, -5), (p.description ?? '').replace(/\s+/g, ' ').replaceAll('|', '\\|')]); }
all.sort((a, b) => a[0].localeCompare(b[0], 'en', { sensitivity: 'base' }));
fs.writeFileSync(path.join(root, 'PLUGIN-LIST.md'), `# Plugins in Jisrcord\n\n**${all.length}** plugins. Turn them on from Jisr Settings → Plugins.\n\n| Plugin | What it does |\n|---|---|\n${all.map(p => `| ${p.join(' | ')} |`).join('\n')}\n`);
console.log(all.length, 'plugins');
