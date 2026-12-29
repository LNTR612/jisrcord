"use strict";
// The key comes in the link, and is taken out of the address so it does not stay in the history
if (location.hash.length > 1) { sessionStorage.setItem("look", location.hash.slice(1)); history.replaceState(null, "", location.pathname); }
const key = sessionStorage.getItem("look") ?? "";
const AR = {
  Overview: "نظرة عامة", Plugins: "البلوقنات", Log: "السجل", Errors: "الأخطاء", Sound: "الصوت", Refused: "المخالفات", Discord: "سجل Discord", Pause: "إيقاف التحديث", Resume: "استئناف", "Copy Report": "نسخ تقرير", Copied: "انتسخ",
  "Jisr is closed. Open Debug Dev from Discord's settings again.": "Jisr مسكر. افتح Debug Dev من إعدادات Discord مرة ثانية.", "Open this page from Debug Dev in Discord's settings.": "افتح هالصفحة من زر Debug Dev في إعدادات Discord.",
  connected: "متصل بـDiscord", "not connected": "مو متصل بـDiscord", paused: "التحديث موقف", "errors in the log": "أخطاء في السجل", Checks: "الفحوصات", "Nothing wrong was found.": "ما فيه شي غلط.", Usage: "الاستهلاك",
  "Discord memory": "ذاكرة Discord", "Discord processor": "معالج Discord", "Jisr memory": "ذاكرة Jisr", "Jisr processor": "معالج Jisr", "Running plugins": "البلوقنات الشغالة", "Plugins with errors": "بلوقنات فيها خطأ", Version: "النسخة", "Outside code": "أكواد خارجية",
  "Nothing was refused.": "ما فيه مخالفات. ولا بلوقن حاول شي ممنوع.", "What Jisr stopped plugins from doing, such as reaching a token, a private request, or code from outside without your permission.": "اللي Jisr منع البلوقنات منه، مثل الوصول للتوكن، أو طلب خاص، أو كود خارجي بدون إذنك.", "times refused": "مرات انمنع", refused: "انمنع", "All parts": "كل الأقسام",
  Plugin: "البلوقن", State: "الحالة", Permissions: "الصلاحيات", Buttons: "الأزرار", Commands: "الأوامر", running: "شغال", "waits for you to allow it": "ينتظر موافقتك", "on, not running": "مفعل وما اشتغل", off: "طافي", yours: "من عندك", "Show off too": "حتى الطافية",
  Search: "بحث", "All plugins": "كل البلوقنات", "Everything": "الكل", "Warnings and errors": "التحذيرات والأخطاء", "Nothing here.": "ما فيه شي.", "No call right now. Join a voice channel, and this fills within a few seconds.": "ما فيه مكالمة الحين. ادخل روم صوتي ويتعبى خلال ثواني.",
  "Your voice": "صوتك", "The stream": "البث", "People in the call": "اللي في المكالمة", Microphone: "المايك", Speaker: "السماعة", "Recording channels": "قنوات التسجيل", stereo: "ستريو", mono: "مونو", Bitrate: "جودة الإرسال", Ping: "البنق", "Packets sent": "الحزم المرسلة", Lost: "الضايع", Jitter: "التذبذب", Codec: "الترميز", "Sample rate": "معدل العينات",
  "Sound processing": "معالجة الصوت", "Echo cancellation": "إلغاء الصدى", "Noise suppression": "إزالة الضجيج", "Automatic gain": "رفع الصوت التلقائي", "Low cut": "قص الترددات المنخفضة", Krisp: "Krisp", on: "شغال", Person: "الشخص", "Packets received": "الحزم الواصلة", Delay: "التأخير", "Sending sound": "يرسل صوت", yes: "إي", no: "لا", "seconds ago": "ثانية", Updated: "آخر تحديث قبل",
  "Stereo is off in Jisr's settings": "الستريو طافي من إعدادات Jisr", "The microphone records in mono": "المايك يسجل مونو", "The microphone was silent while unmuted": "المايك كان ساكت وهو مو مكتوم", "The sound device skipped": "جهاز الصوت قطّع", "normal while you are quiet: EasyEffects cuts the noise to nothing": "عادي وأنت ساكت: EasyEffects يقص الضجيج لين يصير صفر", "times": "مرات", "last at": "آخرها",
  "The ping is high": "البنق عالي", "Your sound is being lost on the way": "صوتك يضيع في الطريق", "The sound device failed": "جهاز الصوت تعطل", "Discord is not connected through Jisr": "Discord مو متصل عن طريق Jisr", "Changes wait for a restart": "فيه تغييرات تنتظر إعادة التشغيل", "Jisr's pages are off": "صفحات Jisr طافية", "has an error": "فيه خطأ", "Automatic gain or low cut is on. They change your voice": "رفع الصوت التلقائي أو قص الترددات المنخفضة شغال، وهذي تغير صوتك",
};
let lines = [];
let data = null, heard = {}, tab = "Overview", paused = false, lost = "", find = "", from = "", loud = false, all = false, cpu = {};
const t = (text) => (data?.arabic && AR[text]) || text, $ = (id) => document.getElementById(id);
/** Everything is put in as text, never as HTML: a log can hold what others wrote. */
const el = (tag, more = {}, ...kids) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(more)) k === "class" ? (e.className = v) : k.startsWith("on") ? e.addEventListener(k.slice(2), v) : e.setAttribute(k, v); e.append(...kids.flat().filter((k) => k != null).map((k) => (k instanceof Node ? k : String(k)))); return e; };
const clock = (at) => new Date(at).toLocaleTimeString("en-GB"), ago = (at) => Math.max(0, Math.round((Date.now() - new Date(at)) / 1000)), mb = (n) => `${Math.round(n / 1048576)} MB`;
const live = () => data.voice.filter((v) => ago(v.at) < 25), call = () => live().filter((v) => v.call).sort((a, b) => (a.at < b.at ? 1 : -1))[0];
const facts = (list) => el("dl", { class: "facts" }, list.filter(([, v]) => v != null).map(([k, v, kind]) => el("div", {}, el("dt", {}, t(k)), el("dd", { class: kind ?? "" }, el("bdi", {}, v)))));
const none = (text = "Nothing here.") => el("p", { class: "none" }, t(text));
const table = (heads, rows) => el("div", { class: "wide" }, el("table", {}, el("thead", {}, el("tr", {}, heads.map((h) => el("th", { scope: "col" }, t(h))))), el("tbody", {}, rows.map((r) => el("tr", {}, r.map((c) => el("td", {}, typeof c === "string" ? el("bdi", {}, c) : c)))))));
const problem = (text) => data.problems.filter((p) => p.text.includes(text)).at(-1);
function checks() {
  const out = [], add = (kind, ...text) => out.push([kind, text.join(" ")]), c = call();
  if (!data.connected) add("bad", t("Discord is not connected through Jisr"));
  for (const p of data.plugins) if (p.on && p.error) add("bad", p.name, t("has an error") + ":", p.error.split("\n")[0]);
  for (const p of data.plugins) { const n = p.on && !p.error ? wrong(p) : []; if (n.length) add("warn", `${p.name}: ${n.length} ${t("errors in the log")}`); }
  for (const id of data.asks ?? []) add("warn", id, t("waits for you to allow it"));
  for (const p of data.plugins) { const n = broke(p).reduce((sum, r) => sum + r.count, 0); if (n) add("warn", `${p.name}: ${n} ${t("times refused")}. ${broke(p).at(-1).text}`); }
  if (data.restart) add("warn", t("Changes wait for a restart"));
  if (!data.pages) add("warn", t("Jisr's pages are off"));
  if (!data.stereo) add("warn", t("Stereo is off in Jisr's settings"));
  else if (data.capture?.channels === 1) add("bad", t("The microphone records in mono"));
  for (const [text, says] of [["microphone is silent", "The microphone was silent while unmuted"], ["device xruns", "The sound device skipped"]]) { const p = problem(text); if (p && ago(p.at) < 1800) add("warn", `${t(says)}: ${p.count} ${t("times")}،`.replace("،", data.arabic ? "،" : ","), t("last at"), clock(p.at), text.startsWith("microphone") && /easyeffects/i.test(c?.microphone ?? "") ? `(${t("normal while you are quiet: EasyEffects cuts the noise to nothing")})` : ""); }
  if (c) {
    if (c.ping > 200) add("warn", `${t("The ping is high")}: ${Math.round(c.ping)} ms`);
    if (c.sent > 500 && c.lost / c.sent > 0.03) add("bad", `${t("Your sound is being lost on the way")}: ${((c.lost / c.sent) * 100).toFixed(1)}%`);
    if (c.failures.some((n) => n > 0)) add("bad", t("The sound device failed"));
    if (data.stereo && (c.processing.gain || c.processing.lowCut)) add("warn", t("Automatic gain or low cut is on. They change your voice"));
  }
  return out;
}
const broke = (p) => data.refusals.filter((r) => r.plugin === p.id);
const wrong = (p) => data.log.filter((l) => l.plugin === p.id && l.level === "error"), broken = () => data.plugins.filter((p) => p.on && (p.error || wrong(p).length));
const load = (who) => (cpu[who] == null ? "…" : `${cpu[who].toFixed(1)}%`);
/** One list with a search field that stays while the rows below it change. */
function listed(rows, sources, every = "All plugins") {
  const box = el("div"), draw = () => box.replaceChildren(rows().length ? el("ol", { class: "log" }, rows().slice(-500).reverse().map((r) => el("li", { class: r.kind }, el("time", {}, clock(r.at)), el("b", {}, r.who), el("span", {}, r.text, r.count > 1 ? ` ×${r.count}` : "", r.more ? el("span", { class: "more" }, `\n${r.more}`) : null)))) : none());
  const input = el("input", { type: "search", placeholder: t("Search"), "aria-label": t("Search"), oninput: (e) => { find = e.target.value.toLowerCase(); draw(); } }); input.value = find;
  const bar = el("div", { class: "filter" }, input);
  if (sources) {
    const pick = el("select", { "aria-label": t("Plugin"), onchange: (e) => { from = e.target.value; draw(); } }, el("option", { value: "" }, t(every)), sources.map((s) => el("option", { value: s }, s))); pick.value = from;
    const level = el("select", { "aria-label": t("State"), onchange: (e) => { loud = e.target.value === "1"; draw(); } }, el("option", { value: "0" }, t("Everything")), el("option", { value: "1" }, t("Warnings and errors"))); level.value = loud ? "1" : "0";
    bar.append(pick, level);
  }
  draw(); redraw = draw;
  return [bar, box];
}
let redraw = null;
const kind = (level) => ({ error: "bad", warn: "warn" })[String(level).toLowerCase()] ?? "", has = (r) => !find || `${r.who} ${r.text} ${r.more ?? ""}`.toLowerCase().includes(find);
const own = () => data.log.map((l) => ({ at: l.at, who: l.plugin, text: l.text, kind: kind(l.level) })), theirs = () => data.problems.map((p) => ({ at: p.at, who: p.target, text: p.text, more: p.more, count: p.count, kind: kind(p.level) }));
const VIEWS = {
  Overview() {
    const bad = checks();
    return [el("h2", {}, t("Checks")), el("ul", { class: "checks" }, bad.length ? bad.map(([k, text]) => el("li", { class: k }, text)) : el("li", {}, t("Nothing wrong was found."))),
      el("h2", {}, t("Usage")), facts([["Discord memory", mb(data.usage.discord.memory)], ["Discord processor", load("discord")], ["Jisr memory", mb(data.usage.jisr.memory)], ["Jisr processor", load("jisr")], ["Running plugins", `${data.plugins.filter((p) => p.running).length} / ${data.plugins.length}`], ["Plugins with errors", broken().length, broken().length ? "warn" : ""], ["Outside code", data.libraries], ["Version", data.version]])];
  },
  Plugins() {
    const box = el("input", { type: "checkbox", onchange: (e) => { all = e.target.checked; draw(true); } }); box.checked = all;
    const state = (p) => (p.running ? ["good", "running"] : (data.asks ?? []).includes(p.id) ? ["warn", "waits for you to allow it"] : p.on ? ["bad", "on, not running"] : ["quiet", "off"]);
    const rows = data.plugins.filter((p) => all || p.on || p.running || broke(p).length).sort((a, b) => !!b.error - !!a.error || b.running - a.running || a.name.localeCompare(b.name));
    return [el("div", { class: "filter" }, el("label", {}, box, " ", t("Show off too"))), rows.length ? table(["Plugin", "State", "Permissions", "Buttons", "Commands"], rows.map((p) => { const [k, s] = state(p); return [[el("div", {}, p.name), el("div", { class: "quiet" }, `${p.id} ${p.version}${p.user ? ` · ${t("yours")}` : ""}`)], [el("div", { class: k }, t(s)), p.on && p.error ? el("div", { class: "bad" }, p.error) : null, p.on && !p.error && wrong(p).length ? el("div", { class: "warn" }, wrong(p).at(-1).text.split("\n")[0]) : null, broke(p).length ? el("div", { class: "warn" }, `${t("refused")}: ${broke(p).at(-1).text}`) : null].filter(Boolean), (p.permissions ?? []).join(" ") || "–", p.buttons || "–", p.commands || "–"]; })) : none()];
  },
  Log: () => listed(() => own().filter((r) => (!from || r.who === from) && (!loud || r.kind) && has(r)), [...new Set(data.log.map((l) => l.plugin))].sort()),
  Errors: () => listed(() => [...own().filter((r) => r.kind === "bad"), ...theirs().filter((r) => r.kind === "bad"), ...data.plugins.filter((p) => p.on && p.error).map((p) => ({ at: Date.now(), who: p.id, text: p.error, kind: "bad" }))].sort((a, b) => new Date(a.at) - new Date(b.at)).filter(has)),
  Sound() {
    const c = call(), onOff = (v) => (v === true ? t("on") : v === false ? t("off") : v ?? null), ms = (v) => (v == null ? null : `${Math.round(v)} ms`), streams = live().filter((v) => !v.call);
    if (!c && !streams.length) return [none("No call right now. Join a voice channel, and this fills within a few seconds.")];
    const people = (v) => table(["Person", "Sending sound", "Packets received", "Lost", "Jitter", "Delay"], v.people.map((p) => { const talks = heard[`${v.call} ${p.id}`]?.now; return [p.name ?? p.id ?? "?", el("span", { class: talks ? "good" : "quiet" }, talks ? t("yes") : t("no")), p.packets ?? "–", p.lost ?? "–", ms(p.jitter) ?? "–", ms(p.delay) ?? "–"]; }));
    const out = [];
    if (c) {
      const n = data.capture?.channels, p = c.processing;
      out.push(el("p", { class: "quiet" }, `${t("Updated")} ${ago(c.at)} ${t("seconds ago")}`), el("h2", {}, t("Your voice")), facts([["Recording channels", n ? `${n} (${t(n > 1 ? "stereo" : "mono")})` : null, n > 1 ? "good" : "warn"], ["Sending sound", c.speaking ? t("yes") : t("no")], ["Bitrate", c.bitrate == null ? null : `${Math.round(c.bitrate / 1000)} / ${Math.round((c.wanted ?? 0) / 1000)} kbps`], ["Ping", ms(c.ping), c.ping > 200 ? "warn" : ""], ["Lost", c.sent ? `${((c.lost / c.sent) * 100).toFixed(1)}%` : null], ["Jitter", ms(c.jitter)], ["Packets sent", c.sent], ["Codec", c.codec], ["Sample rate", c.rate ? `${c.rate} Hz` : null], ["Microphone", c.microphone], ["Speaker", c.speaker]]),
        el("h2", {}, t("Sound processing")), facts([["Automatic gain", p.gain ? `${t("on")} (${Number(p.gainDb ?? 0).toFixed(1)} dB)` : onOff(p.gain)], ["Low cut", onOff(p.lowCut)], ["Echo cancellation", onOff(p.echo)], ["Noise suppression", onOff(p.noise === "off" ? false : p.noise)], ["Krisp", onOff(p.krisp === "off" ? false : p.krisp)]]));
      if (c.people.length) out.push(el("h2", {}, t("People in the call")), people(c));
    }
    for (const s of streams.filter((s) => s.people.length)) out.push(el("h2", {}, t("The stream")), people(s));
    return out;
  },
  Refused: () => [el("p", { class: "quiet" }, t("What Jisr stopped plugins from doing, such as reaching a token, a private request, or code from outside without your permission.")), ...(data.refusals.length ? listed(() => data.refusals.map((r) => ({ at: r.at, who: r.plugin, text: r.text, count: r.count, kind: "warn" })).filter((r) => (!from || r.who === from) && has(r)), [...new Set(data.refusals.map((r) => r.plugin))].sort()) : [none("Nothing was refused.")])],
  // All of Phoenix's own log, newest first
  Discord: () => listed(() => lines.map((l) => ({ at: l.at, who: l.target, text: l.text, more: l.more, kind: kind(l.level) })).filter((r) => (!from || r.who === from) && (!loud || r.kind) && has(r)), [...new Set(lines.map((l) => l.target))].sort(), "All parts"),
};
function draw(whole) {
  document.documentElement.lang = data?.arabic ? "ar" : "en"; document.documentElement.dir = data?.arabic ? "rtl" : "ltr";
  $("pause").textContent = t(paused ? "Resume" : "Pause"); $("copy").textContent = t("Copy Report");
  $("state").className = lost || !data?.connected ? "bad" : ""; $("state").textContent = lost ? t(lost) : !data ? "" : paused ? t("paused") : `Jisr ${data.version} · ${t(data.connected ? "connected" : "not connected")}`;
  if (!data) return;
  const bad = data.plugins.filter((p) => p.on && p.error).length + data.log.filter((l) => l.level === "error").length + data.problems.filter((p) => p.level === "ERROR").length;
  $("tabs").replaceChildren(...Object.keys(VIEWS).map((name) => el("button", { type: "button", role: "tab", "data-tab": name, "aria-selected": String(name === tab), onclick: () => { tab = name; find = from = ""; draw(true); $("tabs").querySelector("[aria-selected=true]").focus(); } }, t(name) + (name === "Errors" && bad ? ` (${bad})` : name === "Refused" && data.refusals.length ? ` (${data.refusals.length})` : ""))));
  // A list redraws only its rows, so what is being typed stays
  if (!whole && redraw) return redraw();
  redraw = null;
  const at = scrollY; $("view").replaceChildren(...[VIEWS[tab]()].flat()); if (!whole) scrollTo(0, at);
}
/** Without ids of people and the name of the home folder, as it is made to be sent to somebody. */
const report = () => [`Jisr ${data.version}, connected ${data.connected}, stereo ${data.stereo}, recording channels ${data.capture?.channels ?? "?"}, pages ${data.pages}`, `Checks:`, ...checks().map(([k, x]) => `- ${k}: ${x}`), `Running: ${data.plugins.filter((p) => p.running).map((p) => `${p.id} ${p.version}`).join(", ")}`, `Sound: ${JSON.stringify(call() ? { ...call(), people: call().people.length } : null)}`, `Refused:`, ...data.refusals.map((r) => `- ${r.plugin}: ${r.text} ×${r.count}`), `Errors:`, ...[...own(), ...theirs()].filter((r) => r.kind).slice(-60).map((r) => `- ${clock(r.at)} ${r.who}: ${r.text}${r.count > 1 ? ` ×${r.count}` : ""} ${r.more ?? ""}`)].join("\n").replace(/(?<![\d.])\d{15,}/g, "ID").replace(/\/home\/[^/\s]+/g, "~");
$("pause").onclick = () => { paused = !paused; draw(); };
$("copy").onclick = async () => { if (!data) return; await navigator.clipboard.writeText(report()); $("copy").textContent = t("Copied"); };
async function look() {
  if (paused) return;
  try {
    const res = await fetch(`/api/debug-data?since=${lines.at(-1)?.n ?? 0}`, { headers: { "x-jisr-look": key } });
    if (!res.ok) { lost = "Open this page from Debug Dev in Discord's settings."; return draw(); }
    const now = await res.json(), first = !data; lost = ""; lines = [...lines, ...now.lines].slice(-3000);
    if (data) for (const who of ["discord", "jisr"]) { const spent = now.usage[who].time - data.usage[who].time; cpu[who] = Math.max(0, (spent / Math.max(1, Date.now() - at)) * 100); }
    at = Date.now();
    // Someone sends sound when more of it arrived than the last time Phoenix counted
    for (const v of now.voice) for (const p of v.people) { const id = `${v.call} ${p.id}`, was = heard[id]; if (was?.at !== v.at) heard[id] = { at: v.at, packets: p.packets, now: !!was && p.packets > was.packets }; }
    data = now; draw(first);
  } catch { lost = "Jisr is closed. Open Debug Dev from Discord's settings again."; draw(); }
}
let at = 0;
(async () => { for (;;) { await look(); await new Promise((next) => setTimeout(next, 2000)); } })();
