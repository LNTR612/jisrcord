// Colours Discord with CSS variables like --bg-primary, and joins class names.
{
  // Styles colour Discord with its CSS variables. All that are on count, the last one most
  const styles = new Map(); // name -> { css, on }
  let worn = false;
  const styled = () => (worn ||= !!core.cleanup(() => jisr.theme("")), jisr.theme([...styles.values()].filter((s) => s.on).map((s) => s.css).join("\n")));
  const styleOf = (style) => { const { name, css } = typeof style === "string" ? { name: style } : { name: style.name ?? "style", css: style.css ?? style.source }; if (css !== undefined) styles.set(name, { on: false, ...styles.get(name), css: String(css) }); const s = styles.get(name); if (!s) throw new Error(`no style called ${name}`); return s; };
  const turn = (on) => (style) => { const s = styleOf(style); if (s.on === on) return false; s.on = on; styled(); return true; };
  api.Styles = {
    enableStyle: turn(true), disableStyle: turn(false), toggleStyle: (style) => turn(!styleOf(style).on)(style), isStyleEnabled: (name) => !!styles.get(name?.name ?? name)?.on,
    setStyleVars: lacks("Styles.setStyleVars"),
    classNameFactory: (prefix = "") => (...names) => { const all = new Set(); for (const n of names) { if (typeof n === "string" && n) all.add(n); else if (Array.isArray(n)) n.filter(Boolean).forEach((x) => all.add(x)); else if (n && typeof n === "object") for (const [k, on] of Object.entries(n)) if (on) all.add(k); } return [...all].map((n) => prefix + n).join(" "); },
  };
}
