// @version 1.0.0
// @permissions gateway rest
jisr.plugin({
  commands: [{ name: "inviteinfo", description: "<link> shows what it is", async run(text) {
    const code = /(?:discord\.gg\/|\/invite\/|^)([\w-]{2,})\s*$/.exec(text)?.[1];
    if (!code) return "Paste an invite after it.";
    const res = await jisr.rest.get(`/invites/${code}?with_counts=true&with_expiration=true`);
    if (!res.ok) return res.status === 404 ? "That invite is gone." : `Discord answered ${res.status}.`;
    const i = res.json();
    return [`**${i.guild?.name ?? i.channel?.name ?? "?"}**`, i.approximate_member_count != null && `👥 ${i.approximate_member_count} · 🟢 ${i.approximate_presence_count}`, i.inviter && `By <@${i.inviter.id}> (${i.inviter.username})`, i.expires_at ? `Ends <t:${Math.floor(Date.parse(i.expires_at) / 1000)}:R>` : "Never ends"].filter(Boolean).join("\n");
  } }],
});
