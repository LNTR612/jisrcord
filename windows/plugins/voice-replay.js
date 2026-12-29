// @version 1.0.0
// @permissions gateway
// @native libvoice_replay.so
// The library hears only the newest of what it is told, so it is told all of how things should be, each time
let on = false; // in a voice channel here, and recording
let muted = false;
let since = 0, until = 0; // what is recorded: from, and up to where once it ended
let save = 0; // when a save was asked for last
let shown = null; // the button

const seconds = () => Math.min(300, Math.max(10, Math.round(Number(jisr.settings.seconds) || 30)));
const tell = () => jisr.native({ call: "voice_replay_set", arg: [on ? 1 : 0, seconds(), jisr.settings.microphone ? 1 : 0, muted ? 1 : 0, save].join(" ") });
const begin = () => { since = Date.now(); until = 0; };

function press() {
  const held = since ? Math.floor(((until || Date.now()) - since) / 1000) : 0;
  if (!held) return void jisr.toast("ما فيه شي مسجل للحين. ادخل روم صوتي أول");
  const long = Math.min(held, seconds());
  save = Math.max(Date.now(), save + 1);
  tell();
  console.info(`Saving the last ${long} seconds`);
  jisr.toast(`أحفظ آخر ${long} ثانية في Music ← Voice Replays`);
}

// It comes with the first channel, and stays for a last save after leaving
function draw() {
  if (shown) return jisr.redraw();
  if (on) shown = jisr.button({ id: "save", place: "account", icon: "Clips", label: "Save voice replay", active: () => on, options: true, onPress: press });
}

function own(s) {
  // A phone in a call has the same user and another session
  if (s.user_id !== jisr.state.me()?.id || s.session_id !== jisr.state.session()) return;
  const was = [on, muted].join();
  muted = !!(s.self_mute || s.mute || s.self_deaf || s.deaf);
  if (s.channel_id && !on) (on = true, begin());
  else if (!s.channel_id && on) (on = false, until = Date.now());
  if ([on, muted].join() === was) return;
  tell();
  draw();
}
const look = () => {
  const me = jisr.state.me()?.id, v = me && jisr.state.voice(me);
  if (v?.channel_id && v.session_id === jisr.state.session()) own({ ...v, user_id: me });
  // Another account, or a new session without the call: the microphone must not go on
  else if (on) (on = false, until = Date.now(), tell(), draw());
};

// The key Arabic keyboards have where English ones have the letter
const LETTERS = Object.fromEntries([..."ضصثقفغعهخحشسيبلاتنمئءؤرىة"].map((c, i) => [c, "qwertyuiopasdfghjklzxcvnm"[i]]));
const latin = (key) => LETTERS[key] ?? String(key).toLowerCase();
const MODIFIERS = { ctrl: "ctrl", control: "ctrl", alt: "alt", shift: "shift", win: "meta", super: "meta", meta: "meta", cmd: "meta" };
function wanted() {
  const parts = String(jisr.settings.shortcut ?? "").split("+").map((p) => p.trim()).filter(Boolean), key = parts.pop();
  const held = parts.map((p) => MODIFIERS[p.toLowerCase()]);
  return key && !held.includes(undefined) ? { key: latin(key), held } : null;
}
function typed(k) {
  const want = wanted();
  if (!want || k.repeat || latin(k.key) !== want.key) return;
  if (["ctrl", "alt", "shift", "meta"].every((m) => !!k[m] === want.held.includes(m))) press();
}

const again = () => { if (on) begin(); tell(); };
jisr.plugin({
  settings: {
    seconds: { type: "slider", title: "Seconds to keep", description: "كم ثانية من اللي فات ينحفظ. تغييره يبدأ التسجيل من جديد", default: 30, min: 10, max: 300, step: 5, onChange: again },
    microphone: { type: "switch", title: "Include my voice", description: "يسجل مايكك، إلا وأنت مسوي ميوت", default: true, onChange: again },
    shortcut: { type: "text", title: "Shortcut", description: "يشتغل و Discord قدامك، مثل Alt+R. فاضي يعني بدون", default: "Alt+R" },
  },
  events: {
    VOICE_STATE_UPDATE: (s) => own(s),
    VOICE_STATE_UPDATE_BATCH: (d) => { for (const s of d.voice_states ?? []) own(s); },
    READY: () => void setTimeout(look, 5000),
    // Named by Linux and by Windows
    "jisr:keydown": typed,
    "equicord:keydown": typed,
  },
  start() { tell(); look(); },
});
