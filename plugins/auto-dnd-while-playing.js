// @version 1.0.0
// @permissions gateway
jisr.plugin({
  settings: { status: { type: "select", title: "Status", description: "", options: [{ label: "Do Not Disturb", value: "dnd" }, { label: "Idle", value: "idle" }, { label: "Invisible", value: "invisible" }], default: "dnd" } },
  send: { 3: (p) => (p.status !== "invisible" && p.activities?.some((a) => a.type === 0) ? { ...p, status: jisr.settings.status } : undefined) },
});
