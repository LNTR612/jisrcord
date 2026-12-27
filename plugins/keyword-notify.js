// @version 1.0.0
// @permissions gateway
const tests = () => String(jisr.settings.words ?? "").split("\n").map((w) => w.trim()).filter(Boolean).map((w) => {
  const re = /^\/(.+)\/([imsu]*)$/.exec(w);
  try {
    if (re) return new RegExp(re[1], re[2]);
  } catch {}
  return { test: (s) => s.toLowerCase().includes(w.toLowerCase()) };
});
jisr.plugin({
  settings: {
    words: { type: "lines", title: "Words", description: "كلمة أو /regex/ في كل سطر", default: "" },
    bots: { type: "switch", title: "From bots too", description: "", default: false },
  },
  events: {
    MESSAGE_CREATE(m) {
      if (!m.content || m.author?.id === jisr.state.me()?.id || (m.author?.bot && !jisr.settings.bots) || !tests().some((t) => t.test(m.content))) return;
      const channel = jisr.state.channel(m.channel_id), guild = jisr.state.guild(m.guild_id);
      jisr.toast(`${m.author.global_name ?? m.author.username}${channel?.name ? ` · #${channel.name}` : ""}${guild ? ` · ${guild.name}` : ""}: ${m.content.slice(0, 200)}`);
    },
  },
});
