// @version 1.0.0
// @permissions messages
const fix = (m) => void (m.content = m.content?.replace(/https:\/\/(?:canary|ptb)\.discord(?:app)?\.com\/channels\//g, "https://discord.com/channels/"));
jisr.plugin({ beforeMessage: fix, beforeEdit: fix });
