// @version 1.0.0
// @permissions gateway messages
const people = new Map();
jisr.plugin({
  beforeMessage(m) {
    const here = [...(people.get(m.channel_id) ?? [])];
    if (here.length) m.content = m.content?.replace(/@someone\b/g, () => `<@${here[Math.floor(Math.random() * here.length)]}>`);
  },
  events: { MESSAGE_CREATE(m) {
    if (!m.author || m.author.bot || m.webhook_id || m.author.id === jisr.state.me()?.id) return;
    if (!people.has(m.channel_id)) people.set(m.channel_id, new Set());
    people.get(m.channel_id).add(m.author.id);
  } },
});
