// @version 1.0.0
// @permissions gateway
const names = () => String(jisr.settings.names ?? "").toLowerCase().split("\n").map((n) => n.trim()).filter(Boolean);
jisr.plugin({
  settings: { names: { type: "lines", title: "Only these", description: "اسم أو آيدي في كل سطر. فاضي يعني كلها", default: "" } },
  events: { MESSAGE_CREATE(m) {
    if (!m.sticker_items?.length) return;
    const only = names(), kept = m.sticker_items.filter((s) => only.length && !only.includes(s.name?.toLowerCase()) && !only.includes(s.id));
    if (kept.length === m.sticker_items.length) return;
    return { ...m, sticker_items: kept, content: m.content || (kept.length ? "" : "-# 🚫 sticker") };
  } },
});
