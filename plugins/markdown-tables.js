// @version 1.0.0
// @permissions gateway
const TABLE = /(?:^|\n)((?:\|[^\n]*\|[ \t]*\n)\|[ \t:|-]+\|[ \t]*(?:\n\|[^\n]*\|[ \t]*)*)/g;
const cells = (line) => line.trim().slice(1, -1).split("|").map((c) => c.trim());
const draw = (table) => {
  const [head, , ...rows] = table.trim().split("\n").map(cells);
  const wide = head.map((_, i) => Math.max(...[head, ...rows].map((r) => (r[i] ?? "").length)));
  const line = (r) => wide.map((w, i) => (r[i] ?? "").padEnd(w)).join(" │ ").trimEnd();
  return "\n```\n" + [line(head), wide.map((w) => "─".repeat(w)).join("─┼─"), ...rows.map(line)].join("\n") + "\n```";
};
const tidy = (m) => {
  if (!m.content?.includes("|") || m.content.includes("```")) return;
  const content = m.content.replace(TABLE, (_, table) => draw(table)).trim();
  if (content !== m.content) return { ...m, content };
};
jisr.plugin({ events: { MESSAGE_CREATE: tidy, MESSAGE_UPDATE: tidy } });
