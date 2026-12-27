// @version 1.0.0
// @permissions messages
const SILENT = 4096;
const flip = () => void (jisr.settings.on = !jisr.settings.on);
jisr.plugin({
  settings: { on: { type: "switch", title: "Send silently", description: "", default: false }, once: { type: "switch", title: "Only the next message", description: "يطفي لحاله بعد أول رسالة", default: false } },
  buttons: [{ id: "silent", place: "titlebar", icon: "BellSlash", label: () => (jisr.settings.on ? "Silent Messages: on" : "Silent Messages: off"), active: () => jisr.settings.on, onPress: flip }],
  beforeMessage(m) {
    if (!jisr.settings.on) return;
    m.flags = (m.flags ?? 0) | SILENT;
    if (jisr.settings.once) jisr.settings.on = false;
  },
});
