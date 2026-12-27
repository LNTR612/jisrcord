// @version 1.0.0
// @permissions messages
jisr.plugin({
  settings: { on: { type: "switch", title: "Reverse", description: "", default: false } },
  commands: [{ name: "reverse", description: "On or off", run: () => ((jisr.settings.on = !jisr.settings.on), jisr.settings.on ? "Reversing." : "Back to normal.") }],
  beforeMessage: (m) => void (jisr.settings.on && m.content && (m.content = [...m.content].reverse().join(""))),
});
