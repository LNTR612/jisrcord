// @version 1.0.0
// @permissions gateway
const last = new Map(); // channel -> its newest message
const keep = (m) => {
  if (m.flags & 64) return;
  last.delete(m.channel_id);
  last.set(m.channel_id, m);
  if (last.size > 200) last.delete(last.keys().next().value);
};
jisr.plugin({
  commands: [{ name: "raw", description: "Opens the last message's text and data", run(_, { channel }) {
    const m = last.get(channel);
    if (!m) return "No message here since Discord started.";
    jisr.page("Raw message", [{ title: "Text", text: m.content || "None" }, { title: "Data", text: JSON.stringify(m, null, 2) }]);
  } }],
  events: { MESSAGE_CREATE: keep },
});
