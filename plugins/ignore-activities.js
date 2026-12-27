// @version 1.0.0
// @permissions gateway
const names = () => String(jisr.settings.names ?? "").toLowerCase().split("\n").map((n) => n.trim()).filter(Boolean);
let last = null;
const hide = (p) => ({ ...p, activities: (p.activities ?? []).filter((a) => !names().some((n) => a.name?.toLowerCase().includes(n))) });
jisr.plugin({
  settings: { names: { type: "lines", title: "Names", description: "اسم في كل سطر", default: "", onChange: () => last && jisr.send(3, hide(last)) } },
  send: { 3: (p) => ((last = p), hide(p)) },
});
