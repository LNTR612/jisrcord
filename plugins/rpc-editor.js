// @version 1.0.0
// @permissions gateway
const rules = () => String(jisr.settings.rules ?? "").split("\n").map((l) => l.split("=>").map((p) => p.trim())).filter((r) => r.length === 2 && r[0]);
let last = null;
const edit = (p) => ({ ...p, activities: (p.activities ?? []).map((a) => {
  if (a.type === 4) return a;
  const out = { ...a };
  for (const key of ["name", "details", "state"]) for (const [from, to] of rules()) if (typeof out[key] === "string") out[key] = out[key].split(from).join(to);
  for (const key of ["details", "state"]) if (out[key] === "") delete out[key];
  return out.name ? out : a;
}) });
jisr.plugin({
  settings: { rules: { type: "lines", title: "Rules", description: "القديم => الجديد، واحد في كل سطر", default: "", onChange: () => last && jisr.send(3, edit(last)) } },
  send: { 3: (p) => ((last = p), edit(p)) },
});
