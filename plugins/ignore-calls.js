// @version 1.0.0
// @permissions gateway
const ids = () => String(jisr.settings.users ?? "").match(/\d{15,20}/g) ?? [];
const quiet = (c) => {
  const me = jisr.state.me()?.id;
  if (!c.ringing?.includes(me)) return;
  const others = jisr.state.channel(c.channel_id)?.recipient_ids ?? [];
  if (ids().length && !others.some((id) => ids().includes(id))) return;
  return { ...c, ringing: c.ringing.filter((id) => id !== me) };
};
jisr.plugin({
  settings: { users: { type: "lines", title: "Only from", description: "آيدي في كل سطر. فاضي يعني الكل", default: "" } },
  events: { CALL_CREATE: quiet, CALL_UPDATE: quiet },
});
