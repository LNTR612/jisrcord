// @version 1.0.0
// @permissions gateway
const last = new Map(); // channel -> its newest message
const keep = (m) => {
  if (m.flags & 64) return;
  last.delete(m.channel_id);
  last.set(m.channel_id, m);
  if (last.size > 200) last.delete(last.keys().next().value);
};
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
function decode(text) {
  let bits = 0, have = 0, hex = "";
  for (const c of text.replace(/=+$/, "").replace(/-/g, "+").replace(/_/g, "/")) {
    bits = ((bits << 6) | LETTERS.indexOf(c)) & 0xffff;
    if ((have += 6) >= 8) hex += "%" + ((bits >> (have -= 8)) & 255).toString(16).padStart(2, "0");
  }
  try { return decodeURIComponent(hex); } catch { return null; }
}
jisr.plugin({
  commands: [{ name: "b64", description: "[text] decodes it, or the last message", run(text, { channel }) {
    const found = ((text || last.get(channel)?.content) ?? "").match(/[A-Za-z0-9+\/_-]{8,}={0,2}/g) ?? [];
    return found.map(decode).filter(Boolean).join("\n") || "No base64 text there.";
  } }],
  events: { MESSAGE_CREATE: keep },
});
