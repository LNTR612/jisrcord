// @version 1.0.0
// @permissions messages
const fix = (m) => void (m.content = m.content?.replace(/`(\d{1,2}):(\d{2})(?::(\d{2}))? ?(am|pm)?`/gi, (all, h, min, s, half) => {
  let hour = Number(h);
  if (half ? hour < 1 || hour > 12 : hour > 23) return all;
  if (Number(min) > 59 || Number(s ?? 0) > 59) return all;
  if (half) hour = (hour % 12) + (/pm/i.test(half) ? 12 : 0);
  const at = new Date();
  at.setHours(hour, Number(min), Number(s ?? 0), 0);
  return `<t:${Math.floor(at / 1000)}:${s ? "T" : "t"}>`;
}));
jisr.plugin({ beforeMessage: fix, beforeEdit: fix });
