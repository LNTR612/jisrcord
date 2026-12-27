// @version 1.0.0
// @permissions messages
jisr.plugin({
  beforeMessage(m) {
    if (!m.message_reference) return;
    m.allowed_mentions = { parse: ["users", "roles", "everyone"], ...m.allowed_mentions, replied_user: false };
  },
});
