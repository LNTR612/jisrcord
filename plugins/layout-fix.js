// @version 1.0.0
// @permissions gateway messages rest
const EN = "`qwertyuiop[]asdfghjkl;'zxcvnm,./~QWERYUIOP{}ASDFHJKL:\"ZXCVNM<>?()";
const AR =
  "ذضصثقفغعهخحجدشسيبلاتنمكطئءؤرىةوزظ" +
  "\u0651\u064E\u064B\u064F\u064C" +
  "إ`÷×؛<>" +
  "\u0650\u064D" +
  "][أـ،/:\"~\u0652}{آ',.؟)(";

const toArabic = { b: "لا", T: "لإ", G: "لأ", B: "لآ" };
const toEnglish = { "\uFEFB": "b", "\uFEF9": "T", "\uFEF7": "G", "\uFEF5": "B" };
[...AR].forEach((letter, at) => {
  toArabic[EN[at]] = letter;
  toEnglish[letter] = EN[at];
});

const words = list => new Set(list.split(" "));
const ARABIC = words(
  "السلام عليكم وعليكم سلام هلا اهلا مرحبا كيف كيفك كيفكم حالك وشلونك شلونك شلونكم وش ايش ليش ليه وين متى مين هذا هذي هذه ذا انا انت انتم انتي هو هي احنا حنا هم من في على الى عن مع بس يا لا نعم ايوه اي طيب تمام اوكي ابي ابغى تبي تبغى يبي عندي عندك الحين الان اليوم بكره بكرا امس صباح مساء الخير خير النور شكرا مشكور عفوا والله الله وانت خلاص يلا تعال تعالوا روح ادخل اطلع اسمع شوف قال قلت كان ما مو مب لو اذا عشان علشان كل شي شيء واحد زين حلو كذا هنا هناك بعد قبل الروم معك معي لك لي له اخوي حبيبي ممكن سوي لعب نلعب"
);
const ENGLISH = words(
  "the and you your are was were what when where who why how this that these those with from have has had not but for can could will would should just like know think want need get got going good nice great okay yes yeah yep nope hello hey thanks thank please sorry lol lmao wait stop here there they them then than she her him his its our out off over now later today tomorrow play game join come back one two all any some more much very really right left new old see look time day night morning voice chat call server link send message done about because maybe work works working help love bro man guys sure fine true did does dont cant im ill lets let its make made take say said tell"
);

const SKIP = /(```[\s\S]*?```|`[^`\n]*`|<[^>\s]+>|:[a-z0-9_+-]+:|https?:\/\/\S+)/i;
const plain = text => text.split(SKIP).filter((_, at) => at % 2 === 0).join(" ");
const count = (text, pattern) => (text.match(pattern) || []).length;
const isArabic = text => count(text, /[\u0621-\u064A\uFEF5-\uFEFC]/g) > count(text, /[a-z]/gi);
const bare = word => word.normalize("NFKC").replace(/[أإآ]/g, "ا").replace(/[^a-z\u0621-\u064A]/gi, "").toLowerCase();

function lamAlef(before, after) {
  const end = !/[\u0621-\u064A]/.test(after);
  if (/i$/i.test(before)) return end || after === "ف" ? "gh" : "b";
  if (/au$/i.test(before)) return "gh";
  if (/ou$/i.test(before) && !/dou$/i.test(before)) return after === "م" ? "b" : "gh";
  return "b";
}

function english(text) {
  let out = "";
  for (let at = 0; at < text.length; at++) {
    if (text[at] === "ل" && "اأإآ".includes(text[at + 1])) {
      out += { "ا": lamAlef(out, text[at + 2] || ""), "أ": "G", "إ": "T", "آ": "B" }[text[++at]];
    } else {
      out += toEnglish[text[at]] || text[at];
    }
  }
  return out;
}

function arabic(text) {
  const typed = /[a-z]/.test(text) ? text : text.toLowerCase();
  return [...typed].map(letter => toArabic[letter] || letter).join("");
}

function convert(text) {
  const change = isArabic(plain(text)) ? english : arabic;
  return text.split(SKIP).map((part, at) => (at % 2 ? part : change(part))).join("");
}

function looksWrong(text) {
  const typed = plain(text).split(/\s+/).filter(Boolean);
  const [own, other] = isArabic(typed.join(" ")) ? [ARABIC, ENGLISH] : [ENGLISH, ARABIC];
  if (!typed.length || typed.some(word => own.has(bare(word)))) return false;
  const fixed = typed.map(word => bare(convert(word)));
  const known = fixed.filter(word => other.has(word) || (other === ARABIC && /^و?ال.{3,}/.test(word)));
  return known.some(word => word.length > 2) && known.length / typed.length >= 0.3;
}

const mine = (m) => m.author?.id === jisr.state.me()?.id;
const send = async (channel, content) => {
  const res = await jisr.rest.post(`/channels/${channel}/messages`, { content });
  if (!res.ok) jisr.toast(`Discord: HTTP ${res.status}`);
};
jisr.plugin({
  history: true,
  settings: { auto: { type: "switch", title: "Fix messages as you send them", description: "يعدل الرسالة وقت الإرسال، بس إذا كلماتها واضح إنها من اللغة الثانية", default: false } },
  beforeMessage(m) { if (jisr.settings.auto && m.content && looksWrong(m.content)) m.content = convert(m.content); },
  commands: [{ name: "fix", description: "<text> يرسل اللي كتبته بلغة الكيبورد الغلط مثل ما قصدته", run: (text, { channel }) => (text ? send(channel, convert(text)) : "fix hgsghl") }],
  buttons: [{ id: "fix", place: "message-menu", label: "Fix keyboard layout",
    rows({ message }) {
      const m = jisr.state.message(message);
      if (!m?.content || !(mine(m) ? /\p{L}/u.test(plain(m.content)) : looksWrong(m.content))) return null;
      return { label: mine(m) ? "Fix keyboard layout" : "What they meant" };
    },
    async onPress({ message, channel }) {
      const m = jisr.state.message(message), content = m && convert(m.content);
      if (!content) return;
      if (!mine(m)) return jisr.page("They meant", content);
      const res = await jisr.rest.patch(`/channels/${channel}/messages/${message}`, { content });
      if (!res.ok) jisr.toast(`ما تعدلت الرسالة (${res.status})`);
    } }],
});
