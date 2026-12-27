// @version 1.0.0
// @permissions rest
const all = () => jisr.storage.get("tags") ?? {};
jisr.plugin({
  commands: [
    { name: "tag", description: "<name> [text for {1} {2} {all}] sends a saved text", async run(text, { channel, args }) {
      const [name, ...rest] = args;
      const saved = all()[name];
      if (!saved) return name ? `No tag called ${name}.` : Object.keys(all()).join(", ") || "No tags yet. Save one with `tagset name text`.";
      const content = saved.replace(/\{all\}/g, rest.join(" ")).replace(/\{(\d+)\}/g, (_, n) => rest[n - 1] ?? "").slice(0, 2000);
      const res = await jisr.rest.post(`/channels/${channel}/messages`, { content });
      if (!res.ok) return `Discord answered ${res.status}.`;
    } },
    { name: "tagset", description: "<name> <text> saves a text", run(text) {
      const [, name, content] = /^(\S+)\s+([^]+)$/.exec(text) ?? [];
      if (!name) return "Write a name, then the text.";
      jisr.storage.set("tags", { ...all(), [name]: content });
      return `Saved. Send it with \`tag ${name}\`.`;
    } },
    { name: "tagdel", description: "<name> deletes a saved text", run(name) {
      const tags = all();
      if (!(name in tags)) return `No tag called ${name}.`;
      delete tags[name];
      jisr.storage.set("tags", tags);
      return "Deleted.";
    } },
  ],
});
