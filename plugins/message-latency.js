// @version 1.0.0
// @permissions gateway
const time = (id) => Number(BigInt(id) >> 22n);
jisr.plugin({
  settings: { seconds: { type: "number", title: "Seconds", description: "يعلّم إذا تأخرت أكثر من كذا", default: 2 } },
  events: { MESSAGE_CREATE(m) {
    if (!/^\d{17,20}$/.test(m.nonce ?? "") || !m.content || m.author?.bot) return;
    const late = (time(m.id) - time(m.nonce)) / 1000;
    if (late >= jisr.settings.seconds && late < 86400) return { ...m, content: `${m.content}\n-# ⏱️ ${late.toFixed(1)}s` };
  } },
});
