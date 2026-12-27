// @version 1.0.0
// @permissions gateway
const last = new Map(); // channel -> its newest message
const keep = (m) => {
  if (m.flags & 64) return;
  last.delete(m.channel_id);
  last.set(m.channel_id, m);
  if (last.size > 200) last.delete(last.keys().next().value);
};
const TO = {
  km: ["mi", (n) => n * 0.621371], mi: ["km", (n) => n * 1.609344], m: ["ft", (n) => n * 3.28084], ft: ["m", (n) => n * 0.3048], cm: ["in", (n) => n / 2.54], in: ["cm", (n) => n * 2.54],
  kg: ["lb", (n) => n * 2.204623], lb: ["kg", (n) => n * 0.45359237], lbs: ["kg", (n) => n * 0.45359237], g: ["oz", (n) => n * 0.035274], oz: ["g", (n) => n * 28.349523],
  l: ["gal", (n) => n * 0.264172], gal: ["l", (n) => n * 3.785412], "km/h": ["mph", (n) => n * 0.621371], mph: ["km/h", (n) => n * 1.609344],
  c: ["°F", (n) => n * 1.8 + 32], f: ["°C", (n) => (n - 32) / 1.8],
};
jisr.plugin({
  commands: [{ name: "convert", description: "[10 km] converts it, or the last message", run(text, { channel }) {
    const found = [...((text || last.get(channel)?.content) ?? "").matchAll(/(-?\d+(?:\.\d+)?) ?°?(km\/h|mph|km|mi|cm|kg|lbs?|gal|ft|in|oz|[mglcf])\b/gi)];
    return found.map(([all, n, unit]) => { const [name, f] = TO[unit.toLowerCase()]; return `${all} = ${Number(f(Number(n)).toFixed(2))} ${name}`; }).join("\n") || "No units there.";
  } }],
  events: { MESSAGE_CREATE: keep },
});
