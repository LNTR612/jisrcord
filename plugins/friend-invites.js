// @version 1.1.0
// @permissions gateway rest
const line = (i) => `discord.gg/${i.code} · <t:${Math.round(new Date(i.expires_at) / 1000)}:R> · ${i.uses ?? 0}/${i.max_uses}`;
const ask = async (method, body) => {
  const res = await jisr.rest[method]("/users/@me/invites", body);
  if (!res.ok) throw new Error(`Discord answered ${res.status}`);
  return res.json();
};
jisr.plugin({
  buttons: [{ id: "invite", place: "user-menu", label: "Copy a Friend Invite", visible: ({ user }) => user === jisr.state.me()?.id, async onPress() { try { jisr.copy(`https://discord.gg/${(await ask("post", {})).code}`); jisr.toast("انتسخ رابط الدعوة"); } catch (err) { jisr.toast(err.message); } } }],
  commands: [
    { name: "invite", description: "Makes a friend invite link", run: async () => line(await ask("post", {})) },
    { name: "invites", description: "Your friend invite links", run: async () => (await ask("get")).map(line).join("\n") || "You have none." },
    { name: "revoke", description: "Revokes all your friend invite links", run: async () => `Revoked ${(await ask("delete")).length}.` },
  ],
});
