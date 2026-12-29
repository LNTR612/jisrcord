// @version 1.4.0
// @permissions gateway
const streams = new Map(); // key -> viewers
const mine = (key) => key?.endsWith(":" + jisr.state.me()?.id);
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const viewers = () => [...streams].filter(([k]) => mine(k)).flatMap(([, v]) => v).filter((id) => id !== jisr.state.me()?.id);
const note = (s) => {
  if (!mine(s.stream_key)) return;
  s = { ...s, viewer_ids: s.viewer_ids ?? streams.get(s.stream_key) ?? [] };
  const before = streams.get(s.stream_key) ?? [];
  streams.set(s.stream_key, s.viewer_ids);
  if (jisr.settings.tell) for (const id of s.viewer_ids) if (!before.includes(id) && id !== jisr.state.me()?.id) jisr.toast(`👀 ${named(id)} يتابع بثك`);
  jisr.redraw();
};
const picture = (id) => { const a = jisr.state.user(id)?.avatar; return a ? `https://cdn.discordapp.com/avatars/${id}/${a}.png?size=80` : `https://cdn.discordapp.com/embed/avatars/${(BigInt(id) >> 22n) % 6n}.png`; };
const live = () => [...streams.keys()].some(mine);
jisr.plugin({
  settings: { showPanel: { type: "switch", title: "Show Panel", description: "Show spectators under screenshare panel", default: true }, tell: { type: "switch", title: "Tell me when someone starts watching", description: "", default: true } },
  buttons: [{ id: "card", place: "card", visible: () => jisr.settings.showPanel && live(), label: () => `SPECTATORS - ${viewers().length}`, under: () => (viewers().length ? "" : "No spectators"),
    // The newest first. A press on a picture opens that person's profile
    items: () => viewers().reverse().slice(0, 8).map((id) => ({ id, label: named(id), image: picture(id), onPress: () => jisr.open(`discord://-/users/${id}`) })) }],
  events: { STREAM_CREATE: note, STREAM_UPDATE: note, STREAM_DELETE: (s) => (streams.delete(s.stream_key), jisr.redraw()) },
});
