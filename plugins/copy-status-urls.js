// @version 1.0.1
// @permissions gateway
const links = new Map();
const note = (p) => {
  const id = p?.user?.id ?? p?.user_id, text = p?.activities?.find((a) => a.type === 4)?.state;
  if (!id || !p.activities) return;
  const link = /https?:\/\/\S+/.exec(text ?? "")?.[0];
  link ? links.set(id, link) : links.delete(id);
};
const friends = () => Object.entries(jisr.state.relationships() ?? {}).filter(([, kind]) => kind === 1).map(([id]) => id);
jisr.plugin({
  // Turned on while Discord is open, it missed what was said at sign-in
  start: () => friends().forEach((id) => note({ user: { id }, ...jisr.state.presence?.(id) })),
  buttons: [{ id: "copy", place: "user-menu", label: "Copy Status Link", visible: ({ user }) => links.has(user), onPress: ({ user }) => (jisr.copy(links.get(user)), jisr.toast("انتسخ الرابط")) }],
  events: { PRESENCE_UPDATE: (p) => void note(p), READY_SUPPLEMENTAL: (d) => void (d.merged_presences?.friends ?? []).forEach(note) },
});
