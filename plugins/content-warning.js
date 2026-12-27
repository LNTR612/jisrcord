// @version 1.0.0
// @permissions gateway
const words = () => String(jisr.settings.words ?? "").toLowerCase().split("\n").map((w) => w.trim()).filter(Boolean);
const cover = (m) => {
  const w = m.content && words().find((w) => m.content.toLowerCase().includes(w));
  if (w && m.author?.id !== jisr.state.me()?.id) return { ...m, content: `⚠️ ||${m.content.replace(/\|\|/g, "")}||` };
};
jisr.plugin({
  settings: { words: { type: "lines", title: "Words", description: "كلمة في كل سطر", default: "" } },
  events: { MESSAGE_CREATE: cover, MESSAGE_UPDATE: cover },
});
