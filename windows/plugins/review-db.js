// @version 2.4.0
// @permissions fetch gateway
const API = "https://manti.vendicated.dev/api/reviewdb", KEEP = 5 * 60000, NOTICE = 3;
const named = (id) => jisr.state.user(id)?.global_name || jisr.state.user(id)?.username || id;
const signedIn = () => jisr.account.signedIn("reviewdb");
const seen = new Map(); // user -> { at, reviews, notice, count, votes }
const slow = (status) => (status === 429 ? "ReviewDB says to slow down. Try again in a few seconds." : `ReviewDB answered ${status}.`);
async function read(id) {
  const old = seen.get(id);
  if (old && Date.now() - old.at < KEEP) return old;
  const res = await jisr.fetch(`${API}/users/${id}/reviews`);
  if (!res.ok) throw new Error(slow(res.status));
  const body = res.json(), all = body.reviews ?? [], reviews = all.filter((r) => r.type !== NOTICE && !(jisr.settings.hideBlockedUsers && jisr.state.relationship(r.sender?.discordID) === 2));
  const now = { at: Date.now(), reviews, notice: all.find((r) => r.type === NOTICE), count: Math.max(reviews.length, body.reviewCount ?? 0), votes: null };
  if (seen.size > 200) seen.delete(seen.keys().next().value);
  seen.set(id, now);
  return now;
}
/** What the user voted, by review: 1 or -1. */
async function votes(id, now) {
  if (now.votes || !signedIn()) return now.votes ?? new Map();
  const res = await jisr.fetch(`${API}/users/${id}/reviews/votes`, { account: "reviewdb", headers: { Accept: "application/json" } }).catch(() => null);
  if (res?.status === 401) return (forget(), new Map());
  let list = [];
  try { list = res?.ok ? res.json().votes ?? [] : []; } catch {}
  return (now.votes = new Map(list.map((v) => [v.reviewID, v.isUpvote ? 1 : -1])));
}
const arabic = !!jisr.arabic?.(), say = (ar, en) => (arabic ? ar : en);
/** Asks the user, and answers whether they agreed. */
const agrees = () => new Promise((done) => {
  const w = jisr.window({
    title: say("اربط ReviewDB", "Connect ReviewDB"), size: "sm",
    body: { type: "stack", gap: 10, children: [
      { type: "text", text: say(`بتنربط بحساب ${named(jisr.state.me()?.id)}.`, `This connects your account ${named(jisr.state.me()?.id)}.`) },
      { type: "text", color: "muted", text: say("ReviewDB بيشوف اسمك وصورتك ورقم حسابك بس. ما يقدر يقرا رسايلك ولا يرسل باسمك.", "ReviewDB will see your name, picture and id, and nothing else. It can't read or send messages.") },
    ] },
    footer: [{ label: say("إلغاء", "Cancel"), variant: "secondary", action: "no" }, { label: say("موافق، اربط", "Authorize"), variant: "primary", action: "yes" }],
    onAction(action) { done(action === "yes"); w.close(); },
    onClose: () => done(false),
  });
});
const later = (text) => (jisr.toast(text), false);
/** Connects the account in front, if ReviewDB takes Jisr. Pasting what its page shows is no way in: that is made up for every mod it does not know. */
async function signIn() {
  if (signedIn()) return true;
  try {
    if (!(await jisr.account.accepts("reviewdb"))) return later(say("موقع ReviewDB ما يقبل الربط من جسر للحين. قراءة التقييمات شغالة، والكتابة تشتغل لحالها أول ما يضيفونه.", "ReviewDB does not take sign-ins from Jisr yet. Reading works, and writing will by itself once they add it."));
    if (!(await agrees())) return false;
    await jisr.account.link("reviewdb");
    jisr.toast(say("انربط ReviewDB ✓", "Connected to ReviewDB."));
    return true;
  } catch (err) {
    console.warn(err.message);
    if (/try again/.test(err.message)) return later(say("ReviewDB مشغول. جرب بعد دقيقة.", "ReviewDB is busy. Try again in a minute."));
    if (/captcha/.test(err.message)) return later(say("ديسكورد طلب كابتشا، فما تم الربط. جرب بعد شوي.", "Discord asked for a captcha, so it is not connected. Try again later."));
    return later(`${say("ما تم الربط", "Not connected")}: ${err.message}`);
  }
}
/** Forgets a sign-in that ReviewDB does not know, so the next press connects anew. */
const forget = () => (jisr.account.signOut("reviewdb"), seen.forEach((of) => (of.votes = null)));
/** Asks ReviewDB for something as the user. Jisr adds their sign-in, which this plugin never sees. */
async function act(path, method, body, quiet) {
  const res = await jisr.fetch(API + path, { method, account: "reviewdb", headers: { Accept: "application/json", "Content-Type": "application/json" }, body: body && JSON.stringify(body) });
  let said;
  try { said = res.json().message; } catch {}
  // Some of its requests answer that with 500
  if (res.status === 401 || /^(Invalid Token|Unauthorized)/i.test(said ?? "")) {
    forget();
    said = say("ReviewDB ما يعرف الربط المحفوظ، فانشال. اربط من جديد.", "ReviewDB does not know this sign-in, so it is gone. Connect again.");
  }
  if (!quiet || !res.ok) jisr.toast(said || (res.ok ? "Done." : slow(res.status)));
  return res.ok;
}
async function vote(id, review, way) {
  // The question took the place of the page
  if (!signedIn()) return void ((await signIn()), await open(id));
  const now = await read(id), all = await votes(id, now), had = all.get(review.id) ?? 0, next = had === way ? 0 : way;
  if (!(await act(`/reviews/${review.id}/vote`, next ? "POST" : "DELETE", next ? { isUpvote: next > 0 } : undefined, true))) return;
  next ? all.set(review.id, next) : all.delete(review.id);
  review.score = (review.score ?? 0) + next - had;
  await open(id, true);
}
async function change(id, method, body) {
  if (!(await act(`/users/${id}/reviews`, method, body))) return signedIn() ? undefined : open(id, true);
  seen.delete(id);
  await open(id, true);
}
const day = (r) => { const d = new Date(r.timestamp * 1000); return `${d.getMonth() + 1}/${d.getDate()}/${d.getFullYear()}`; };
const face = (r) => r.sender?.profilePhoto || "https://cdn.discordapp.com/embed/avatars/0.png";
const icons = (r) => (r.sender?.badges ?? []).map((b) => b.icon).filter(Boolean);
async function open(id, update = false) {
  const now = await read(id), all = await votes(id, now), me = jisr.state.me()?.id, mine = now.reviews.find((r) => r.sender?.discordID === me);
  const row = (r) => ({
    image: face(r), user: r.sender?.discordID, title: r.sender?.username ?? "?", icons: icons(r), note: jisr.settings.hideTimestamps ? "" : day(r), text: jisr.plain(r.comment), score: r.score ?? 0, vote: all.get(r.id) ?? 0,
    ...(r === mine ? { onRemove: () => change(id, "DELETE", { reviewid: r.id }) } : { onUp: () => vote(id, r, 1), onDown: () => vote(id, r, -1) }),
  });
  const notice = jisr.settings.showWarning && now.notice && { image: face(now.notice), title: now.notice.sender?.username ?? "Warning", tag: "SYSTEM", icons: icons(now.notice), text: now.notice.comment, bright: true };
  jisr.page(`${named(id)}'s Reviews (${now.count} ${now.count === 1 ? "Review" : "Reviews"})`, [
    ...(notice ? [notice] : []), ...now.reviews.slice(0, 90).map(row), ...(now.reviews.length ? [] : ["Nobody has written one yet."]),
  ], {
    key: id, update,
    write: signedIn()
      ? { hint: mine ? `Update your review of ${named(id)}` : `Review ${named(id)}`, onSend: (text) => text?.trim() && change(id, "PUT", { userid: id, comment: text.trim() }) }
      : { hint: "You need to authorize to review users!", onPress: async () => void (await signIn(), await open(id)) },
  });
}
/** Says once after signing in to Discord how many wrote about the user since the last time. */
async function news() {
  const me = jisr.state.me()?.id;
  if (!me || !jisr.settings.notifyReviews || !signedIn()) return;
  const { reviews } = await read(me), newest = Math.max(0, ...reviews.map((r) => Number(r.id) || 0)), last = jisr.storage.get("newest");
  if (newest !== last) jisr.storage.set("newest", newest);
  const fresh = last === undefined ? 0 : reviews.filter((r) => Number(r.id) > last && r.sender?.discordID !== me).length;
  if (fresh) jisr.toast(`You have ${fresh} new ${fresh === 1 ? "review" : "reviews"}.`);
}
jisr.plugin({
  events: { READY: () => void setTimeout(() => news().catch((err) => console.warn(err.message)), 5000) },
  settings: {
    notifyReviews: { type: "switch", title: "Notify Reviews", description: "Notify about new reviews on startup", default: true },
    showWarning: { type: "switch", title: "Show Warning", description: "Display warning to be respectful at the top of the reviews list", default: true },
    hideTimestamps: { type: "switch", title: "Hide Timestamps", description: "Hide timestamps on reviews", default: false },
    hideBlockedUsers: { type: "switch", title: "Hide Blocked Users", description: "Hide reviews from blocked users", default: true, onChange: () => seen.clear() },
    out: { type: "switch", title: "Sign out of ReviewDB", description: "يطلعك من ReviewDB · Turn it on to sign out", default: false, onChange(on) { if (on) (forget(), jisr.toast("Signed out of ReviewDB."), setTimeout(() => (jisr.settings.out = false), 500)); } } },
  buttons: [{
    id: "reviews", place: "profile", label: "User Reviews",
    async show({ user }) {
      if (jisr.state.user(user)?.bot) return null;
      const { reviews, count } = await read(user), images = reviews.map((r) => r.sender?.profilePhoto).filter(Boolean).slice(0, 3);
      return { images, more: count - images.length };
    },
    onPress: ({ user }) => open(user).catch((err) => jisr.toast(err.message)),
  }],
});
