// @version 1.0.0
// @permissions gateway
const words = () => String(jisr.settings.words ?? "").toLowerCase().split(/[,\n]/).map((w) => w.trim()).filter(Boolean);
jisr.plugin({
  settings: { words: { type: "lines", title: "Words", description: "كلمة في كل سطر", default: "" } },
  events: {
    MESSAGE_CREATE(m) {
      if (m.author?.id === jisr.state.me()?.id || m.flags & 64) return;
      const text = [m.content, ...(m.embeds ?? []).flatMap((e) => [e.title, e.description])].filter(Boolean).join("\n").toLowerCase();
      if (words().some((w) => text.includes(w))) return false;
    },
  },
});
