// @version 1.4.0
// @permissions gateway rest requests
// It shows quests and takes part in one when told to. Watching and playing stay with the user.
let quests = [], problem = "";
const date = (v) => Date.parse(v ?? "") || 0, pad = (n) => String(n).padStart(2, "0");
const day = (v) => { const d = new Date(date(v)); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`; };
const list = (key) => jisr.storage.get(key) ?? [];
const nameOf = (q) => (q.config?.messages?.quest_name ?? q.id).replace(/\s*quest$/i, "").trim() || q.id;
const game = (q) => q.config?.messages?.game_title ?? q.config?.application?.name ?? "";
const reward = (q) => (q.config?.rewards_config?.rewards ?? []).map((r) => r.messages?.name ?? (r.orb_quantity ? `${r.orb_quantity} Orbs` : null)).filter(Boolean).join(", ");
const tasks = (q) => Object.entries((q.config?.task_config_v2 ?? q.config?.task_config)?.tasks ?? {});
const HOW = { WATCH_VIDEO: "شاهد الفيديو", WATCH_VIDEO_ON_MOBILE: "شاهد الفيديو من الجوال", PLAY_ON_DESKTOP: "العب", PLAY_ON_DESKTOP_V2: "العب", STREAM_ON_DESKTOP: "ابثّ اللعبة", PLAY_ACTIVITY: "العب النشاط", PLAY_ON_XBOX: "العب على Xbox", PLAY_ON_PLAYSTATION: "العب على PlayStation" };
const over = (q) => date(q.config?.expires_at) && date(q.config.expires_at) <= Date.now();
const claimable = (q) => !!q.user_status?.completed_at && !q.user_status.claimed_at && !(date(q.config?.rewards_config?.rewards_expire_at) && date(q.config.rewards_config.rewards_expire_at) <= Date.now());
const FIELDS = { name: "quest", quest: "quest", game: "game", title: "game", pub: "pub", publisher: "pub" };
/** Terms like `fortnite, pub:epic`, and combinations like `4:PLAY_ON_DESKTOP`: a kind of reward and a task. */
function matches(q, terms, combos) {
  const of = { quest: nameOf(q).toLowerCase(), game: game(q).toLowerCase(), pub: (q.config?.messages?.game_publisher ?? "").toLowerCase() };
  for (const term of String(terms ?? "").toLowerCase().split(",").map((t) => t.trim()).filter(Boolean)) {
    const [, field, rest] = /^(\w+):\s*(.+)$/.exec(term) ?? [];
    if (FIELDS[field] ? of[FIELDS[field]].includes(rest) : Object.values(of).some((v) => v.includes(term))) return true;
  }
  const set = String(combos ?? "").split(",").map((c) => c.trim()).filter(Boolean), kinds = (q.config?.rewards_config?.rewards ?? []).map((r) => r.type), does = tasks(q).map(([t]) => t);
  return set.length > 0 && kinds.length > 0 && does.length > 0 && kinds.every((k) => does.every((t) => set.includes(`${k}:${t}`) || set.includes(`${t}:${k}`)));
}
const started = (q) => !!q.user_status && (!!q.user_status.completed_at || !!q.user_status.claimed_at || Object.values(q.user_status.progress ?? {}).some((p) => p.value > 0));
const on = () => !jisr.settings.disableQuestsEverything;
const hidden = (q) => !started(q) && matches(q, jisr.settings.hiddenQuestTerms, jisr.settings.hiddenQuestCombinations);
const quiet = (q) => !started(q) && matches(q, jisr.settings.preventNotificationTerms, jisr.settings.preventNotificationCombinations);
const group = (q) => (q.user_status?.claimed_at ? "CLAIMED" : over(q) && !q.user_status?.completed_at ? "EXPIRED" : list("ignored").includes(q.id) ? "IGNORED" : "UNCLAIMED");
const SORTS = { "Recent ASC": (a, b) => date(a.config?.starts_at) - date(b.config?.starts_at), "Expiring ASC": (a, b) => date(a.config?.expires_at) - date(b.config?.expires_at), "Claimed ASC": (a, b) => date(a.user_status?.claimed_at) - date(b.user_status?.claimed_at) };
const sorted = (all, how) => { const by = SORTS[String(how).replace("DESC", "ASC")] ?? SORTS["Expiring ASC"], turn = /DESC$/.test(how) ? -1 : 1; return [...all].sort((a, b) => turn * by(a, b)); };
/** What is left for the user, a finished one first, since its reward waits. */
const open = () => (on() ? quests.filter((q) => group(q) === "UNCLAIMED" && !hidden(q) && (claimable(q) || !q.user_status?.completed_at)) : []);
const counted = () => open().filter((q) => !quiet(q));
/** All that the page shows, in the order that was picked. */
function shown() {
  const skip = String(jisr.settings.hiddenQuestStatuses ?? "").toUpperCase().split(/[\s,]+/), order = String(jisr.settings.questOrder ?? "").toUpperCase().split(/[\s,]+/).filter((g) => g in GROUPS);
  return [...new Set([...order, ...Object.keys(GROUPS)])].filter((g) => !skip.includes(g)).flatMap((g) => {
    const all = sorted(quests.filter((q) => group(q) === g && !hidden(q)), jisr.settings[GROUPS[g]]);
    return g === "UNCLAIMED" ? [...all.filter(claimable), ...all.filter((q) => !claimable(q) && !q.user_status?.completed_at)] : all;
  });
}
const GROUPS = { UNCLAIMED: "unclaimedSubsort", CLAIMED: "claimedSubsort", IGNORED: "ignoredSubsort", EXPIRED: "expiredSubsort" };
const sound = (which) => { const url = String(jisr.settings[`${which}Sound`] ?? "").trim(); if (/^https:\/\//.test(url)) jisr.play(url, Number(jisr.settings[`${which}Volume`])); };
function state(q) {
  if (q.user_status?.claimed_at) return `🎁 استلمتها ${day(q.user_status.claimed_at)}`;
  if (group(q) === "EXPIRED") return "⌛ انتهت";
  if (group(q) === "IGNORED") return "🙈 مخفية";
  if (claimable(q)) return "✅ خلصت، استلم جائزتك من صفحة Quests";
  if (!q.user_status?.enrolled_at) return "⚪ ما قبلتها";
  const done = tasks(q).map(([type, t]) => [q.user_status.progress?.[type]?.value ?? 0, t.target]).sort((a, b) => b[0] / b[1] - a[0] / a[1])[0];
  const at = line().indexOf(q);
  return `${at > 0 ? `🕒 في الدور، قبلها ${at}` : "🔵 دورها الحين"}${done?.[1] ? ` (${Math.min(100, Math.floor((done[0] / done[1]) * 100))}%)` : ""}`;
}
/** Quests the user took and has not finished, in the order they took them. The first is the one to do now. */
const line = () => quests.filter((q) => q.user_status?.enrolled_at && !q.user_status.completed_at && !over(q) && group(q) === "UNCLAIMED").sort((a, b) => (b.id === jisr.storage.get("first")) - (a.id === jisr.storage.get("first")) || date(a.user_status.enrolled_at) - date(b.user_status.enrolled_at));
const how = (q) => tasks(q).map(([type, t]) => `${HOW[type] ?? type}${t.target >= 60 ? ` ${Math.round(t.target / 60)} دقيقة` : ""}`).join(" أو ");
let enrolling = false;
async function enroll(q) {
  const res = await jisr.rest.post(`/quests/${q.id}/enroll`, { location: 11, is_targeted: false, metadata_raw: null });
  if (res.ok) q.user_status = { ...q.user_status, enrolled_at: new Date().toISOString() };
  return res;
}
/** Accepts what is new, one by one, so they line up. Doing them is still up to the user. */
async function enrollAll(asked = false) {
  if (enrolling || (!asked && jisr.storage.get("paused"))) return;
  enrolling = true;
  try {
    for (const q of counted().filter((q) => !q.user_status?.enrolled_at)) {
      if (!asked && (!jisr.settings.autoEnrollQuests || jisr.storage.get("paused"))) break;
      const res = await enroll(q);
      if (!res.ok) { if (asked) jisr.toast(`وقف القبول (${res.status})`); break; }
      await jisr.sleep(3000);
    }
  } finally { enrolling = false; }
}
async function look() {
  if (!jisr.state.session() || !on()) return;
  const res = await jisr.rest.get("/quests/@me");
  problem = res.ok ? "" : `Discord: HTTP ${res.status}`;
  if (!res.ok) return;
  const got = res.json(), excluded = (got.excluded_quests ?? []).map((q) => q.id);
  quests = got.quests ?? [];
  const known = jisr.storage.get("known"), knownOut = jisr.storage.get("excluded"), told = list("told"), now = counted();
  // The first time, all of them would be new
  const fresh = known ? now.filter((q) => !known.includes(q.id) && !q.user_status?.enrolled_at) : [], done = open().filter((q) => claimable(q) && !told.includes(q.id)), out = knownOut ? excluded.filter((id) => !knownOut.includes(id)) : [];
  const queue = line(), before = jisr.storage.get("line"), waits = before ? queue.slice(1).filter((q) => !before.includes(q.id)) : [];
  // One left the line because it is finished, so the next one's turn came
  const next = before?.[0] && before[0] !== queue[0]?.id && quests.some((q) => q.id === before[0] && q.user_status?.completed_at) ? queue[0] : null;
  jisr.storage.set("line", queue.map((q) => q.id));
  if (jisr.settings.questQueue) {
    for (const q of waits) jisr.toast(`🕒 ${nameOf(q)} في الدور، بعد ${nameOf(queue[queue.indexOf(q) - 1])}`);
    if (next) jisr.toast(`▶️ الدور على ${nameOf(next)}: ${how(next)}`);
  }
  jisr.storage.set("known", quests.map((q) => q.id));
  jisr.storage.set("excluded", excluded);
  if (done.length) jisr.storage.set("told", [...told, ...done.map((q) => q.id)].slice(-200));
  if (fresh.length) {
    if (jisr.settings.notifyOnNewQuests) jisr.toast(fresh.length === 1 ? `🎁 مهمة جديدة: ${nameOf(fresh[0])}${reward(fresh[0]) ? `\n${reward(fresh[0])}` : ""}` : `🎁 ${fresh.length} مهمات جديدة`);
    sound("newQuestAlert");
  }
  if (done.length) {
    if (jisr.settings.notifyOnQuestComplete) for (const q of done) jisr.toast(`✅ خلصت مهمة ${nameOf(q)}، استلم جائزتك`);
    sound("questCompletedAlert");
  }
  if (out.length) {
    if (jisr.settings.notifyOnNewExcludedQuests) jisr.toast(`🎁 ${out.length} مهمة جديدة مو متاحة لك`);
    sound("newExcludedQuestAlert");
  }
  jisr.redraw();
  if (jisr.settings.autoEnrollQuests) enrollAll().catch((err) => console.error(err));
}
const lookNow = () => look().catch((err) => console.error(err));
let last = 0;
const tick = () => { if (Date.now() - last >= Math.max(300, Number(jisr.settings.questFetchInterval) || 2700) * 1000) (last = Date.now()), lookNow(); };
const hide = (ids) => (jisr.storage.set("ignored", [...new Set([...list("ignored"), ...ids])]), jisr.redraw(), draws());
let pressedAt = 0;
/** Discord's page, and pressed again right after, Jisr's list. */
const press = () => {
  const again = Date.now() - pressedAt < 3000;
  pressedAt = again ? 0 : Date.now();
  return on() && !again && jisr.settings.questButtonOpens !== "list" ? jisr.open("discord://-/quest-home") : show();
};
const acceptAll = async () => { jisr.toast("يقبلها وحدة وحدة ويحطها بالدور"); await enrollAll(true); await show(); };
const first = (q) => (jisr.storage.set("first", q.id), jisr.storage.set("line", line().map((x) => x.id)), draws());
const unhide = (q) => (jisr.storage.set("ignored", list("ignored").filter((id) => id !== q.id)), jisr.redraw(), draws());
const pause = () => (jisr.storage.set("paused", !jisr.storage.get("paused")), draws(), jisr.storage.get("paused") || lookNow());
const accept = async (q) => { const res = await enroll(q); jisr.toast(res.ok ? `قبلت ${nameOf(q)}: ${how(q)}` : `ما انقبلت (${res.status})`); if (res.ok) await show(); };
const about = (q, i) => ({ title: `${i + 1}. ${nameOf(q)}${game(q) && game(q) !== nameOf(q) ? ` · ${game(q)}` : ""}`, text: [state(q), reward(q) && `🎁 ${reward(q)}`, group(q) === "UNCLAIMED" && how(q), group(q) === "UNCLAIMED" && !claimable(q) && `تنتهي ${day(q.config?.expires_at)}`].filter(Boolean).join("\n"), buttons: [...(group(q) === "UNCLAIMED" && !q.user_status?.enrolled_at ? [{ label: "Accept", onPress: () => accept(q) }] : []), ...(line().indexOf(q) > 0 ? [{ label: "Do First", onPress: () => first(q) }] : []), group(q) === "IGNORED" ? { label: "Unhide", onPress: () => unhide(q) } : { label: "Hide", onPress: () => hide([q.id]) }, { label: "Copy ID", onPress: () => jisr.copy(q.id) }] });
async function show() {
  if (!on()) return jisr.toast("مهمات Discord مطفية من إعدادات Questify");
  await lookNow();
  draws();
}
function draws() {
  const all = shown(), buttons = [...(counted().some((q) => !q.user_status?.enrolled_at) ? [{ label: "Queue All", onPress: acceptAll }] : []), { label: "Refresh", onPress: show }, ...(jisr.settings.autoEnrollQuests ? [{ label: jisr.storage.get("paused") ? "Resume Auto-enroll" : "Pause Auto-enroll", onPress: pause }] : []), ...(all.length ? [{ label: "Hide All", danger: true, onPress: () => hide(open().map((q) => q.id)) }] : []), ...(list("ignored").length ? [{ label: "Show Hidden", onPress: () => (jisr.storage.set("ignored", []), jisr.redraw(), draws()) }] : [])];
  jisr.page(`Quests (${counted().length})`, [...(all.length ? all.slice(0, 40).map(about) : [{ text: problem || "ما فيه مهمات لك الحين" }]), { buttons }]);
}
const toggle = (title, description, value = false, more = {}) => ({ type: "switch", title, description, default: value, ...more });
const text = (title, description, value = "", more = {}) => ({ type: "string", title, description, default: value, ...more });
const pick = (title, description, value, options, more = {}) => ({ type: "select", title, description, default: value, options: Object.entries(options).map(([value, label]) => ({ value, label })), ...more });
const volume = (title) => ({ type: "slider", title, description: "من 0 إلى 100", default: 100, min: 0, max: 100 });
const draw = { onChange: () => jisr.redraw() };
const TIMES = { "Expiring ASC": "Expiring Soonest", "Expiring DESC": "Expiring Latest", "Recent DESC": "Most Recent", "Recent ASC": "Oldest First" }, CLAIMS = { "Claimed DESC": "Recently Claimed", "Claimed ASC": "Oldest Claimed", ...TIMES };
jisr.plugin({
  settings: {
    disableQuestsEverything: toggle("Disable all Quest features", "يوقف كل شي يخص المهمات في Discord", false, { onChange: () => (jisr.redraw(), lookNow()) }),
    disableAccountPanelPromo: toggle("Disable Quest promos", "بدون إعلانات المهمات فوق حسابك وفي قوائم الأصدقاء والأعضاء", true),
    autoEnrollQuests: toggle("Auto-enroll in eligible Quests", "يقبل المهمات الجديدة لحاله. تنفيذها عليك", false, { onChange: (v) => v && lookNow() }),
    questButtonDisplay: pick("Quest button", "متى يطلع الزر في قائمة السيرفرات", "always", { always: "Always show", unclaimed: "Only when unclaimed Quests exist", never: "Never show" }, draw),
    questButtonOpens: pick("Quest button opens", "صفحة المهمات حقت Discord، وضغطتين ورا بعض تفتح قائمة Jisr اللي فيها الدور والإخفاء. أو القائمة على طول", "discord", { discord: "Discord's Quests page", list: "Jisr's list" }),
    questQueue: toggle("Queue Quests", "إذا قبلت أكثر من مهمة، يرتبها بالدور ويقول لك وش اللي بعدها إذا خلصت وحدة. المشاهدة واللعب عليك", true),
    questButtonIndicator: pick("Button indicator", "وش يبين على الزر إذا باقي لك مهمات", "both", { both: "Color & count", badge: "Count only", pill: "Color only", none: "None" }, draw),
    notifyOnQuestComplete: toggle("Notify when a Quest completes", "", true), notifyOnNewQuests: toggle("Notify when new Quests are detected", "", true), notifyOnNewExcludedQuests: toggle("Notify on new excluded Quests", "مهمات نزلت بس مو لحسابك"),
    questCompletedAlertSound: text("Completed sound", "رابط https لصوت، وفاضي بدون صوت"), questCompletedAlertVolume: volume("Completed sound volume"),
    newQuestAlertSound: text("New Quest sound", "رابط https لصوت، وفاضي بدون صوت"), newQuestAlertVolume: volume("New Quest sound volume"),
    newExcludedQuestAlertSound: text("Excluded Quest sound", "رابط https لصوت، وفاضي بدون صوت"), newExcludedQuestAlertVolume: volume("Excluded Quest sound volume"),
    questFetchInterval: { type: "number", title: "Fetch interval", description: "كل كم ثانية يشوف الجديد، وأقل شي 300", default: 2700, min: 300, max: 86400 },
    hiddenQuestTerms: text("Hidden terms", "كلمات بينها فاصلة. تقدر تحدد name: أو game: أو pub:", "", draw), hiddenQuestCombinations: text("Hidden combinations", "نوع الجائزة والمهمة، مثل 4:PLAY_ON_DESKTOP", "", draw),
    preventNotificationTerms: text("Terms without alerts", "تبقى في الصفحة بدون إشعار ولا تنحسب في العدد", "", draw), preventNotificationCombinations: text("Combinations without alerts", "نفس الشي بنوع الجائزة والمهمة", "", draw),
    questOrder: text("Quest order", "ترتيب المجموعات", "UNCLAIMED, CLAIMED, IGNORED, EXPIRED"), hiddenQuestStatuses: text("Hidden groups", "مجموعات ما تبيها في الصفحة، من اللي فوق"),
    unclaimedSubsort: pick("Sort unclaimed", "", "Expiring ASC", TIMES), claimedSubsort: pick("Sort claimed", "", "Claimed DESC", CLAIMS), ignoredSubsort: pick("Sort ignored", "", "Recent DESC", TIMES), expiredSubsort: pick("Sort expired", "", "Expiring DESC", TIMES),
  },
  // What Discord asks to advertise a quest somewhere, and with everything off, all about quests
  requests: { "*": (r) => {
    if (/^\/quests\/(decision|get-decisions)$/.test(r.path) && (jisr.settings.disableAccountPanelPromo || !on())) return false;
    if (/^\/quests(\/|$)/.test(r.path) && !on()) return false;
  } },
  events: { READY: () => void setTimeout(lookNow, 5000), QUESTS_USER_STATUS_UPDATE: () => void setTimeout(lookNow, 500) },
  start: () => void setInterval(tick, 3000),
});
const says = (what) => ["both", what].includes(jisr.settings.questButtonIndicator);
// It comes and goes with its setting
let button = null;
const place = () => {
  const how = jisr.settings.questButtonDisplay, want = on() && how !== "never" && (how !== "unclaimed" || counted().length > 0);
  if (want && !button) button = jisr.button({ id: "quests", place: "servers", icon: "Quests", label: () => { const n = counted().length; return n && says("badge") ? `Quests (${n})` : "Quests"; }, active: () => says("pill") && counted().length > 0, onPress: press });
  else if (!want && button) (button.remove(), (button = null));
};
place();
setInterval(place, 1000);
