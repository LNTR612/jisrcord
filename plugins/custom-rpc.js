// @version 1.0.0
// @permissions gateway
const ID = "jisr:rpc";
let presence = null; // what Phoenix last said, so your status and games stay
const started = Date.now();
const activity = () => {
  const s = jisr.settings;
  if (!s.name) return null;
  const out = { id: ID, name: s.name, type: Number(s.type) || 0, flags: 0 };
  if (s.details) out.details = s.details;
  if (s.state) out.state = s.state;
  if (s.elapsed) out.timestamps = { start: started };
  if (out.type === 1) out.url = s.url || "https://twitch.tv/discord";
  return out;
};
const add = (p) => ({ ...p, activities: [...(p.activities ?? []).filter((a) => a.id !== ID), activity()].filter(Boolean) });
const push = () => presence && jisr.send(3, add(presence));
jisr.plugin({
  settings: {
    name: { type: "text", title: "Name", description: "اسم اللعبة أو النشاط. فاضي يعني طافي", default: "", onChange: push },
    type: { type: "select", title: "Type", description: "", options: [{ label: "Playing", value: 0 }, { label: "Streaming", value: 1 }, { label: "Listening to", value: 2 }, { label: "Watching", value: 3 }, { label: "Competing in", value: 5 }], default: 0, onChange: push },
    details: { type: "text", title: "First line", description: "", default: "", onChange: push },
    state: { type: "text", title: "Second line", description: "", default: "", onChange: push },
    url: { type: "text", title: "Stream address", description: "للنوع Streaming فقط", default: "", onChange: push },
    elapsed: { type: "switch", title: "Show time passed", description: "", default: true, onChange: push },
  },
  send: { 3(p) { presence = p; return add(p); } },
  events: {
    READY(d) {
      const s = d.sessions?.find((x) => x.session_id === d.session_id) ?? d.sessions?.[0];
      presence = { status: s?.status && s.status !== "offline" ? s.status : "online", since: 0, activities: [], afk: false };
      setTimeout(push, 3000);
    },
  },
  stop: () => presence && jisr.send(3, presence),
});
