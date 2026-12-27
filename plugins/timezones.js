// @version 1.0.0
// @permissions gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const clock = (minutes) => new Date(Date.now() + minutes * 60000).toISOString().slice(11, 16);
jisr.plugin({
  commands: [
    { name: "tz", description: "<@user> <+3 | -4:30> saves their time zone", run(text) {
      const id = idOf(text), z = /([+-])(\d{1,2})(?::?(\d{2}))?\s*$/.exec(text);
      if (!id || !z || z[2] > 14) return "Like this: `tz @user +3`";
      const minutes = (z[1] === "-" ? -1 : 1) * (z[2] * 60 + Number(z[3] ?? 0));
      jisr.storage.set("zones", { ...jisr.storage.get("zones"), [id]: minutes });
      return `Saved. It is ${clock(minutes)} for <@${id}>.`;
    } },
    { name: "time", description: "<@user> shows the time where they are", run(text) {
      const id = idOf(text), minutes = jisr.storage.get("zones")?.[id];
      return !id ? "Mention someone or paste their id." : minutes == null ? `No time zone saved for <@${id}>. Save it with \`tz\`.` : `🕒 ${clock(minutes)} for <@${id}>`;
    } },
  ],
});
