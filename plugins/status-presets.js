// @version 1.0.0
// @permissions rest
const all = () => jisr.storage.get("presets") ?? {};
const apply = async (body) => {
  const res = await jisr.rest.patch("/users/@me/settings", body);
  return res.ok ? "Status changed." : `Discord answered ${res.status}.`;
};
jisr.plugin({
  commands: [
    { name: "status", description: "<online|idle|dnd|invisible> or a preset's name", run(name) {
      if (["online", "idle", "dnd", "invisible"].includes(name)) return apply({ status: name });
      const p = all()[name];
      return p ? apply({ custom_status: { text: p } }) : `Presets: ${Object.keys(all()).join(", ") || "none yet"}`;
    } },
    { name: "statusset", description: "<name> <text> saves a preset", run(text) {
      const [, name, value] = /^(\S+)\s+([^]+)$/.exec(text) ?? [];
      if (!name) return "Write a name, then the text.";
      jisr.storage.set("presets", { ...all(), [name]: value.slice(0, 128) });
      return `Saved ${name}.`;
    } },
  ],
});
