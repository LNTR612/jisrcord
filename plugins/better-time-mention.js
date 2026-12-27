// @version 1.0.0
// @permissions messages
const UNITS = { s: 1, m: 60, h: 3600, d: 86400, w: 604800 };
const fix = (m) => void (m.content = m.content?.replace(/@time ((?:\d+ ?(?:s|m|h|d|w)[a-z]* ?)+)/gi, (all, parts) => {
  let seconds = 0;
  for (const [, n, unit] of parts.matchAll(/(\d+) ?([smhdw])/gi)) seconds += n * UNITS[unit.toLowerCase()];
  return `<t:${Math.floor(Date.now() / 1000) + seconds}:R>${/ $/.test(parts) ? " " : ""}`;
}));
jisr.plugin({ beforeMessage: fix, beforeEdit: fix });
