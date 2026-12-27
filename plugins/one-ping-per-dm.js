// @version 1.0.0
// @permissions gateway
const waiting = new Set();
jisr.plugin({
  events: {
    MESSAGE_CREATE(m) {
      if (m.guild_id || m.flags & 64) return;
      if (m.author?.id === jisr.state.me()?.id) return void waiting.delete(m.channel_id);
      if (waiting.has(m.channel_id)) return { ...m, flags: (m.flags ?? 0) | 4096 };
      waiting.add(m.channel_id);
    },
    MESSAGE_ACK: (a) => void waiting.delete(a.channel_id),
  },
});
