// @version 1.1.0
// @looks CustomSounds
// The sounds themselves are changed inside Phoenix, by looks/. It reads the setting `sounds`, which is made
// of the boxes below.
const NAMES = { message1: "رسالة", mention2: "منشن", mention3: "منشن (ثاني)", user_join: "أحد دخل الروم", user_leave: "أحد طلع", user_moved: "أحد انتقل", mute: "ميوت", unmute: "فك الميوت", deafen: "دفن", undeafen: "فك الدفن", disconnect: "طلعت من الروم", call_ringing: "مكالمة", stream_started: "بدأ بث", stream_ended: "انتهى البث", ptt_start: "زر التحدث", ptt_stop: "ترك زر التحدث" };
const now = () => jisr.settings.sounds ?? {};
const good = (to) => to === "off" || /^[a-z0-9_]+$/.test(to) || /^(~|\/).+\.(mp3|wav|ogg|oga|flac)$/i.test(to);
const change = (id) => (to) => {
  const all = { ...now() };
  to = String(to ?? "").trim();
  if (!to) delete all[id];
  else if (good(to)) all[id] = to;
  else return; // still being written
  jisr.settings.sounds = all;
};
jisr.plugin({
  settings: Object.fromEntries(Object.entries(NAMES).map(([id, ar]) => [`sound_${id}`, { type: "text", title: id, description: `${ar}. مسار ملف مثل ~/Music/ding.mp3، أو off، أو اسم صوت ثاني من هنا. فاضي يعني صوت Discord`, default: now()[id] ?? "", onChange: change(id) }])),
});
