// Writes EQUICORD.md: which of Equicord's plugins Jisr has. node tools/equicord-list.mjs <Equicord checkout>
import fs from 'node:fs'; import path from 'node:path';
const src = path.join(process.argv[2], 'src'), have = new Map(), done = [], left = [];
for (const d of ['plugins', 'dist/equicord']) for (const f of fs.readdirSync(d).filter(f => f.endsWith('.json'))) { const i = JSON.parse(fs.readFileSync(path.join(d, f))); if (/Equicord\/tree/.test(i.github ?? '')) have.set(i.github.split('/').at(-1).toLowerCase(), { ...i, own: d === 'plugins' }); }
for (const d of ['plugins', 'equicordplugins']) for (const e of fs.readdirSync(path.join(src, d))) {
  const p = path.join(src, d, e), file = [p, p + '/index.tsx', p + '/index.ts'].find(x => fs.existsSync(x) && fs.statSync(x).isFile()); if (e.startsWith('_') || !file) continue;
  const text = fs.readFileSync(file, 'utf8'), at = text.indexOf('definePlugin('); if (at < 0) continue;
  const name = /name:\s*["'`]([^"'`]+)/.exec(text.slice(at))?.[1] ?? e, mine = have.get(e.toLowerCase());
  mine ? done.push(`| ${name} | ${mine.own ? 'مكتوب من جديد' : 'كود Equicord نفسه'} | ${mine.description.split(' · ')[0]} |`) : left.push(name);
}
fs.writeFileSync('EQUICORD.md', `<div dir="rtl">\n\n# بلوقنات Equicord في Jisr\n\nموجود **${done.length}** من ${done.length + left.length}.\n\n## الموجود\n\n| البلوقن | من وين | وش يسوي |\n|---|---|---|\n${done.join('\n')}\n\n## الباقي (${left.length})\n\nهذي مو موجودة. أغلبها يعدّل واجهة Discord نفسها أو صوته أو المتصفح، وPhoenix ما فيه الصفحة اللي تعدّلها. فيه شوي منها ممكن ينكتب لاحقًا.\n\n${left.join('، ')}\n\n</div>\n`);
console.log(`${done.length} of ${done.length + left.length}`);
