// @version 1.1.0
// @restart
// Jisr's pages draw the Theme page while this is on, and read the CSS in the themes folder themselves.
// Without a theme on, the colours below are what shows.
const COLORS = { "Discord": "", "كحلي": "#1b2440", "بنفسجي": "#2a1d3f", "أخضر غامق": "#16281f", "عنابي": "#331a22", "بني": "#2b2119", "رمادي": "#1e1f22", "أسود": "#060607", "وردي فاتح": "#f3dbe4", "سماوي فاتح": "#d9e8f5" };
const parse = (hex) => /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim())?.slice(1).map((x) => parseInt(x, 16));
const hex = (rgb) => "#" + rgb.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("");
// Towards white above zero, towards black under it
const shade = (rgb, by) => rgb.map((v) => (by > 0 ? v + (255 - v) * by : v * (1 + by)));
function css() {
  const base = parse(jisr.settings.color || COLORS[jisr.settings.preset] || "");
  if (!base) return "";
  const light = (base[0] * 299 + base[1] * 587 + base[2] * 114) / 1000 > 140, accent = parse(jisr.settings.accent || "");
  const vars = {
    "--bg-tertiary": hex(shade(base, light ? -0.08 : -0.3)), "--bg-secondary": hex(shade(base, light ? -0.04 : -0.15)), "--bg-primary": hex(base), "--bg-elevated": hex(shade(base, light ? 0.4 : 0.08)),
    ...(accent && { "--accent": hex(accent) }),
    ...(light ? { "--text-1": "#060607", "--text-2": "#2e3338", "--text-3": "#4e5058", "--text-4": "#6d6f78" } : { "--text-1": "#f5f5f7", "--text-2": "#dbdee1", "--text-3": "#b5bac1", "--text-4": "#949ba4" }),
  };
  return `:root { ${Object.entries(vars).map(([k, v]) => `${k}: ${v};`).join(" ")} }`;
}
const apply = () => jisr.theme(css());
jisr.plugin({
  settings: {
    preset: { type: "select", name: "Color", description: "لون جاهز، إذا ما فيه ثيم شغال من صفحة Theme", default: "Discord", options: Object.keys(COLORS).map((value) => ({ label: value, value })), onChange: apply },
    color: { type: "string", name: "Custom color", description: "لونك أنت مثل #1b2440، وإذا فاضي ياخذ اللون الجاهز", default: "", onChange: apply },
    accent: { type: "string", name: "Accent", description: "لون الأزرار والروابط، مثل #5865f2", default: "", onChange: apply },
  },
  start: apply,
  stop: () => jisr.theme(""),
});
