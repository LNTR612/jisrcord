// @version 1.0.0
// @permissions gateway
let last = null, inside = false;
const dress = (p) => (inside && p.status !== "invisible" ? { ...p, status: jisr.settings.status } : p);
const look = () => {
  const now = !!jisr.state.voice(jisr.state.me()?.id);
  if (now === inside) return;
  inside = now;
  if (last) jisr.send(3, dress(last));
};
jisr.plugin({
  settings: { status: { type: "select", title: "Status in voice", description: "", options: [{ label: "Do Not Disturb", value: "dnd" }, { label: "Idle", value: "idle" }, { label: "Online", value: "online" }, { label: "Invisible", value: "invisible" }], default: "dnd" } },
  send: { 3: (p) => ((last = p), dress(p)) },
  events: { VOICE_STATE_UPDATE: (s) => void (s.user_id === jisr.state.me()?.id && setTimeout(look, 50)) },
  stop: () => last && inside && jisr.send(3, last),
});
