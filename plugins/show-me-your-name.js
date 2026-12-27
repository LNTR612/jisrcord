// @version 1.0.0
// @permissions gateway
jisr.plugin({
  events: {
    MESSAGE_CREATE(m) {
      const u = m.author;
      if (!m.member || !u?.username || u.bot || m.webhook_id) return;
      const name = m.member.nick || u.global_name;
      if (!name || name.toLowerCase() === u.username) return;
      return { ...m, member: { ...m.member, nick: `${name} (${u.username})` } };
    },
  },
});
