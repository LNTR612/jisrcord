// @version 1.0.0
// @permissions messages
const rules = () => String(jisr.settings.rules ?? "").split("\n").map((l) => l.split("=>")).filter((p) => p.length === 2 && p[0].trim()).map(([from, to]) => {
  const re = /^\/(.+)\/([gimsu]*)$/.exec(from.trim());
  try {
    return [re ? new RegExp(re[1], re[2].includes("g") ? re[2] : re[2] + "g") : from.trim(), to.trim().replace(/\\n/g, "\n")];
  } catch {
    return ["", ""];
  }
}).filter(([from]) => from);
const apply = (m) => {
  // Code blocks stay as written
  m.content = (m.content ?? "").split(/(```[^]*?```|`[^`]*`)/).map((part, i) => (i % 2 ? part : rules().reduce((s, [from, to]) => (typeof from === "string" ? s.split(from).join(to) : s.replace(from, to)), part))).join("");
};
jisr.plugin({
  settings: { rules: { type: "lines", title: "Rules", description: "قاعدة في كل سطر: كلمة => بديل، أو /regex/i => بديل", default: "" } },
  beforeMessage: apply,
  beforeEdit: apply,
});
