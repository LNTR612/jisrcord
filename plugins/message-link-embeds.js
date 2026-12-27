// @version 1.0.0
// @permissions gateway rest
const LINK = /https:\/\/(?:canary\.|ptb\.)?discord(?:app)?\.com\/channels\/(?:\d+|@me)\/(\d{15,20})\/(\d{15,20})/;
async function show(m) {
  const [, channel, id] = LINK.exec(m.content) ?? [];
  if (!id || !jisr.state.channel(channel)) return;
  const res = await jisr.rest.get(`/channels/${channel}/messages?limit=1&around=${id}`);
  const to = res.ok && res.json().find((x) => x.id === id);
  if (!to) return;
  const a = to.author, picture = to.attachments?.find((f) => f.content_type?.startsWith("image/"));
  jisr.emit("MESSAGE_UPDATE", { ...m, embeds: [...(m.embeds ?? []), {
    type: "rich", description: (to.content || (to.attachments?.length ? "📎" : "…")).slice(0, 2000),
    author: { name: a.global_name || a.username, ...(a.avatar && { icon_url: `https://cdn.discordapp.com/avatars/${a.id}/${a.avatar}.png` }) },
    footer: { text: `#${jisr.state.channel(channel).name ?? "DM"}` }, timestamp: to.timestamp,
    ...(picture && { image: { url: picture.url, proxy_url: picture.proxy_url, width: picture.width, height: picture.height } }),
  }] });
}
jisr.plugin({ events: { MESSAGE_CREATE: (m) => void (m.content && !(m.flags & 64) && show(m).catch((err) => console.error(err))) } });
