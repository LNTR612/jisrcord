// Names and Discord ids of Vencord's and Equicord's authors, as their own source lists them.
import fs from 'node:fs'; import path from 'node:path';
export function people(src) {
  const text = fs.readFileSync(path.join(src, 'utils/constants.ts'), 'utf8'), at = text.indexOf('export const EquicordDevs = '), out = { Devs: {}, EquicordDevs: {} };
  for (const [table, part] of [['Devs', text.slice(0, at)], ['EquicordDevs', text.slice(at)]])
    for (const [, key, name, id] of part.matchAll(/(\w+|"[^"]+"):\s*\{\s*name:\s*"([^"]*)",\s*id:\s*(\d+)n/g)) out[table][key.replaceAll('"', '')] ??= { name, id };
  return out;
}
/** `Name:id, Name:id` for a plugin's `authors: [...]`. */
export function authors(entry, known) {
  const list = /authors:\s*\[([^\]]*)\]/.exec(entry)?.[1] ?? '', out = [];
  for (const m of list.matchAll(/(Devs|EquicordDevs)\.(\w+)|name:\s*"([^"]+)",\s*id:\s*(\d+)n/g)) {
    const who = m[1] ? known[m[1]][m[2]] ?? { name: m[2], id: '0' } : { name: m[3], id: m[4] };
    out.push(`${who.name.replace(/[,:]/g, ' ')}${who.id === '0' ? '' : ':' + who.id}`);
  }
  return out.join(', ');
}
