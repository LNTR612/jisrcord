// The user's themes. Needs the `themes` permission.
{
  // Told of the themes folder's changes, which are looked for only while somebody listens
  const watchers = new Set();
  let looking, seen;
  const look = () => { const now = JSON.stringify(jisr.themes.list()); if (now !== seen) { seen = now; for (const fn of [...watchers]) some(fn); } };
  api.Themes = {
    getThemesList: () => jisr.themes.list().map((name) => ({ name, fileName: `${name}.css` })), getThemeData: (name) => jisr.themes.read(name),
    saveTheme: (name, css) => jisr.themes.write(name, css), deleteTheme: (name) => jisr.themes.delete(name),
    addThemeChangeListener(fn) { watchers.add(fn); if (looking === undefined) { seen = JSON.stringify(jisr.themes.list()); looking = setInterval(look, 3000); } },
    removeThemeChangeListener(fn) { const had = watchers.delete(fn); if (!watchers.size && looking !== undefined) (clearInterval(looking), (looking = undefined)); return had; },
    initQuickCssThemeStore() {},
  };
}
