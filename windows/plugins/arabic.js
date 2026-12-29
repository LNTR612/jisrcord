// @version 1.1.0
// @permissions gateway rest
// Jisr puts the Arabic texts in the place of "English, UK" while Discord starts (lang/ar.json,
// native/language.c). This makes that the language Discord shows.
const PLACE = "en-GB";
jisr.plugin({
  start() {
    const started = !jisr.state.session(); // together with Discord, not switched on later
    const wait = setInterval(async () => {
      const me = jisr.state.me();
      if (!me?.id || !jisr.state.session()) return;
      clearInterval(wait);
      if (!started) jisr.toast("أعد تشغيل Discord عشان تطلع الواجهة بالعربي");
      if (me.locale === PLACE) return;
      const res = await jisr.rest.patch("/users/@me/settings", { locale: PLACE });
      if (!res.ok) jisr.toast("ما قدرت أغير اللغة. اختر English, UK من إعدادات اللغة والوقت");
    }, 250);
  },
});
