// @version 1.0.0
// @permissions gateway
const allowed = () => String(jisr.settings.allowed ?? "").toLowerCase().split("\n").map((n) => n.trim()).filter(Boolean);
const plain = (m) => {
  if (!m.content?.includes("<")) return;
  const ok = allowed(), content = m.content.replace(/<a?:(\w+):(\d+)>/g, (all, name, id) => (ok.includes(name.toLowerCase()) || ok.includes(id) ? all : `:${name}:`));
  if (content !== m.content) return { ...m, content };
};
jisr.plugin({ settings: { allowed: { type: "lines", title: "Allowed", description: "اسم أو آيدي في كل سطر", default: "" } }, events: { MESSAGE_CREATE: plain, MESSAGE_UPDATE: plain } });
