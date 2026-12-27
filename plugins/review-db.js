// @version 1.0.0
// @permissions fetch gateway
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
jisr.plugin({
  commands: [{ name: "reviews", description: "<@user> opens their reviews", async run(text) {
    const id = idOf(text);
    if (!id) return "Mention someone or paste their id.";
    const res = await jisr.fetch(`https://manti.vendicated.dev/api/reviewdb/users/${id}/reviews`);
    if (!res.ok) return `ReviewDB answered ${res.status}.`;
    const all = (res.json().reviews ?? []).filter((r) => r.type !== 3); // 3 is ReviewDB's own notice
    jisr.page(`Reviews of ${named(id)} (${all.length})`, all.length ? all.slice(0, 50).map((r) => ({ title: r.sender?.username ?? "?", text: r.comment })) : "Nobody has written one yet.");
  } }],
});
