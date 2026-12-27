// @version 1.0.0
// @permissions gateway
const names = () => Object.fromEntries([...String(jisr.settings.names ?? "").matchAll(/^\s*(\d{15,20})\s*=\s*(.+?)\s*$/gm)].map((m) => [m[1], m[2]]));
jisr.plugin({
  settings: { names: { type: "lines", title: "Names", description: "آيدي = الاسم، واحد في كل سطر", default: "" } },
  events: { MESSAGE_CREATE(m) {
    const name = names()[m.author?.id];
    if (!name) return;
    return m.member ? { ...m, member: { ...m.member, nick: name } } : { ...m, author: { ...m.author, global_name: name } };
  } },
});
