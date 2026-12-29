// @version 2.0.0
// @permissions messages requests
const names = new Map(); // the real name -> the one others see, so upload and message agree
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const two = (n, size = 2) => String(n).padStart(size, "0");
const METHODS = [
  () => Array.from({ length: Math.min(64, Math.max(1, Number(jisr.settings.randomisedLength) || 7)) }, () => LETTERS[Math.floor(Math.random() * LETTERS.length)]).join(""),
  () => jisr.settings.consistent || "image",
  // A bitmap camera's kind of name: a time today, in microseconds
  () => String(Date.now() * 1000 - Math.floor(Math.random() * 864e8)),
  () => { const d = new Date(), parts = { YYYY: d.getFullYear(), MM: two(d.getMonth() + 1), DD: two(d.getDate()), HH: two(d.getHours()), mm: two(d.getMinutes()), SSS: two(d.getMilliseconds(), 3), ss: two(d.getSeconds()) }; return String(jisr.settings.dateFormat).replace(/YYYY|MM|DD|HH|mm|SSS|ss/g, (part) => parts[part]); },
];
const hide = (file) => {
  if (!file?.filename || !jisr.settings.anonymiseByDefault) return;
  if (!names.has(file.filename)) {
    const spoiler = jisr.settings.spoilerMessages || file.filename.startsWith("SPOILER_") ? "SPOILER_" : "", ext = /(\.tar)?\.[^.]{1,8}$/.exec(file.filename)?.[0] ?? "";
    names.set(file.filename, spoiler + (METHODS[Number(jisr.settings.method)] ?? METHODS[0])().replace(/[/\\:*?"<>|]/g, "_") + ext);
    setTimeout(() => names.clear(), 600000);
  }
  file.filename = names.get(file.filename);
};
const again = () => names.clear();
jisr.plugin({
  settings: {
    anonymiseByDefault: { type: "switch", title: "Anonymise By Default", description: "Whether to anonymise file names by default", default: true, onChange: again },
    spoilerMessages: { type: "switch", title: "Spoiler Messages", description: "Spoiler messages", default: false, onChange: again },
    method: { type: "select", title: "Method", description: "Anonymising method", options: [{ label: "Random Characters", value: 0 }, { label: "Consistent", value: 1 }, { label: "Timestamp", value: 2 }, { label: "Date", value: 3 }], default: 0, onChange: again },
    randomisedLength: { type: "number", title: "Randomised Length", description: "Random characters length", default: 7, onChange: again },
    consistent: { type: "text", title: "Consistent", description: "Consistent filename", default: "image", onChange: again },
    dateFormat: { type: "text", title: "Date Format", description: "Date format (YYYY, MM, DD, HH, mm, ss, SSS are supported)", default: "YYYY-MM-DD_HH-mm-ss-SSS", onChange: again },
  },
  requests: { "POST /channels/*/attachments": (r) => void r.body?.files?.forEach(hide) },
  beforeMessage: (m) => void m.attachments?.forEach(hide),
});
