// @version 1.0.0
// @permissions requests
jisr.plugin({
  settings: { on: { type: "switch", title: "Hide typing", description: "", default: true } },
  commands: [{ name: "typing", description: "Hide or show that you type", run: () => ((jisr.settings.on = !jisr.settings.on), jisr.settings.on ? "Typing is hidden." : "Typing is shown.") }],
  requests: { "POST /channels/*/typing": () => (jisr.settings.on ? false : undefined) },
});
