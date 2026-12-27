// @version 1.0.0
// @permissions messages requests
const names = new Map(); // the real name -> the one others see, so upload and message agree
const LETTERS = "abcdefghijklmnopqrstuvwxyz0123456789";
const hide = (file) => {
  if (!file?.filename) return;
  if (!names.has(file.filename)) {
    const spoiler = file.filename.startsWith("SPOILER_") ? "SPOILER_" : "";
    const ext = /(\.tar)?\.[^.]{1,8}$/.exec(file.filename)?.[0] ?? "";
    names.set(file.filename, spoiler + Array.from({ length: Math.min(32, Math.max(3, Number(jisr.settings.length) || 7)) }, () => LETTERS[Math.floor(Math.random() * LETTERS.length)]).join("") + ext);
    setTimeout(() => names.clear(), 600000);
  }
  file.filename = names.get(file.filename);
};
jisr.plugin({
  settings: { length: { type: "number", title: "Length", description: "عدد حروف الاسم", default: 7 } },
  requests: { "POST /channels/*/attachments": (r) => void r.body?.files?.forEach(hide) },
  beforeMessage: (m) => void m.attachments?.forEach(hide),
});
