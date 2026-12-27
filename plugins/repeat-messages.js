// @version 1.0.0
// @permissions gateway rest
const last = new Map();
jisr.plugin({
  commands: [{ name: "repeat", description: "Say the last message again", async run(_, { channel }) {
    const content = last.get(channel);
    if (!content) return "No message here since Discord started.";
    const res = await jisr.rest.post(`/channels/${channel}/messages`, { content, allowed_mentions: { parse: [] } });
    if (!res.ok) return `Discord answered ${res.status}.`;
  } }],
  events: { MESSAGE_CREATE: (m) => void (m.content && !(m.flags & 64) && last.set(m.channel_id, m.content)) },
});
