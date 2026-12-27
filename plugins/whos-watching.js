// @version 1.0.0
// @permissions gateway
const streams = new Map(); // key -> viewers
const mine = (key) => key?.endsWith(":" + jisr.state.me()?.id);
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const viewers = () => [...streams].filter(([k]) => mine(k)).flatMap(([, v]) => v).filter((id) => id !== jisr.state.me()?.id);
const note = (s) => {
  if (!mine(s.stream_key) || !s.viewer_ids) return;
  const before = streams.get(s.stream_key) ?? [];
  streams.set(s.stream_key, s.viewer_ids);
  if (jisr.settings.tell) for (const id of s.viewer_ids) if (!before.includes(id) && id !== jisr.state.me()?.id) jisr.toast(`👀 ${named(id)} يتابع بثك`);
  jisr.redraw();
};
const text = () => viewers().map((id) => `<@${id}>`).join(" ") || "Nobody is watching.";
jisr.plugin({
  settings: { tell: { type: "switch", title: "Tell me when someone starts watching", description: "", default: true } },
  buttons: [{ id: "eyes", place: "titlebar", icon: "Eye", label: () => `Watching you: ${viewers().length}`, active: () => viewers().length > 0, onPress: () => jisr.page("Who's Watching", viewers().map(named).join("\n") || "Nobody is watching, or you aren't streaming.") }],
  commands: [{ name: "watching", description: "Who is watching your stream", run: text }],
  events: { STREAM_CREATE: note, STREAM_UPDATE: note, STREAM_DELETE: (s) => (streams.delete(s.stream_key), jisr.redraw()) },
});
