// @version 1.0.0
// @permissions gateway
const blocked = (id) => !!id && jisr.state.relationship(id) === 2;
const message = (m) => (blocked(m.author?.id) || (jisr.settings.replies && blocked(m.referenced_message?.author?.id)) ? false : undefined);
jisr.plugin({
  settings: { replies: { type: "switch", title: "Replies to them too", description: "", default: false } },
  events: { MESSAGE_CREATE: message, TYPING_START: (d) => (blocked(d.user_id) ? false : undefined) },
});
