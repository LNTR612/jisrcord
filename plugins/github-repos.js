// @version 1.0.0
// @permissions gateway rest fetch
const idOf = (text) => /\d{15,20}/.exec(text)?.[0];
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
jisr.plugin({
  commands: [{ name: "repos", description: "<@user> opens their GitHub projects", async run(text) {
    const id = idOf(text);
    if (!id) return "Mention someone or paste their id.";
    const res = await jisr.rest.get(`/users/${id}/profile`);
    if (!res.ok) return `Discord answered ${res.status}.`;
    const name = res.json().connected_accounts?.find((c) => c.type === "github")?.name;
    if (!name) return "They don't show a GitHub account.";
    const hub = await jisr.fetch(`https://api.github.com/users/${encodeURIComponent(name)}/repos?sort=pushed&per_page=30`, { headers: { "User-Agent": "Jisr" } });
    if (!hub.ok) return `GitHub answered ${hub.status}.`;
    jisr.page(`${name} on GitHub`, hub.json().sort((a, b) => b.stargazers_count - a.stargazers_count).map((r) => ({ title: `${r.name} ⭐ ${r.stargazers_count}`, text: [r.description, r.language, r.html_url].filter(Boolean).join("\n") })));
  } }],
});
