// @version 1.0.0
// @permissions gateway
let leaving = 0;
jisr.plugin({
  settings: { minutes: { type: "number", title: "Minutes", description: "ما يرجعك إذا مر وقت أطول من كذا", default: 10 } },
  send: { 4(s) {
    clearTimeout(leaving);
    if (s.channel_id) jisr.storage.set("last", { ...s, at: Date.now() });
    // Quitting leaves too. Only a leave Discord outlives is one you meant.
    else leaving = setTimeout(() => jisr.storage.set("last", null), 5000);
  } },
  start() {
    if (jisr.state.session()) return; // switched on while Discord was already open
    const wait = setInterval(() => {
      if (!jisr.state.session()) return;
      clearInterval(wait);
      const s = jisr.storage.get("last");
      if (!s || Date.now() - s.at > jisr.settings.minutes * 60000 || !jisr.state.channel(s.channel_id)) return;
      setTimeout(() => {
        if (jisr.state.voice(jisr.state.me()?.id)) return;
        const { at, ...state } = s;
        jisr.send(4, state);
      }, 2000);
    }, 250);
    // While you stay, the time you were last there moves along
    setInterval(() => {
      const s = jisr.storage.get("last");
      if (s && jisr.state.voice(jisr.state.me()?.id)) jisr.storage.set("last", { ...s, at: Date.now() });
    }, 60000);
  },
});
