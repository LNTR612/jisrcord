// @version 1.1.0
// @default on
// @permissions gateway
let real = null; // the voice state Phoenix last asked for
const mask = (s) => ({ ...s, self_deaf: true, self_mute: jisr.settings.mute || s.self_mute });
const push = () => {
  if (real?.channel_id) jisr.send(4, jisr.settings.on ? mask(real) : real);
};
const set = (on) => {
  jisr.settings.on = on;
  push();
  return on ? "🎧 Fake deafen: **on**" : "🎧 Fake deafen: **off**";
};
const mine = (s) => {
  if (!jisr.settings.on || !real || s.user_id !== jisr.state.me()?.id || s.session_id !== jisr.state.session()) return s;
  // Phoenix keeps seeing its own buttons as they really are
  return { ...s, self_deaf: real.self_deaf, self_mute: real.self_mute };
};
jisr.plugin({
  settings: {
    on: { type: "switch", title: "Fake deafen", description: "شغّل أو طفّ الدفن الوهمي", default: false, onChange: push },
    mute: { type: "switch", title: "Look muted too", description: "ديسكورد يبين كل مدفّن كمكتوم، فبدونه تنكشف", default: true, onChange: push },
  },
  buttons: [
    {
      id: "deafen",
      place: "account",
      // Discord's headphones with a mask over them
      icon: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#000" stroke-width="2" d="M3.5 12V10a8.5 8.5 0 0 1 17 0v2"/><rect x="1.5" y="10.5" width="4.5" height="8" rx="2"/><rect x="18" y="10.5" width="4.5" height="8" rx="2"/><path fill-rule="evenodd" d="M7.5 12.5h9V16a4.5 4.5 0 0 1-9 0ZM9 14a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0-2.2 0ZM12.8 14a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0-2.2 0Z"/></svg>`,
      label: () => (jisr.settings.on ? "Stop Fake Deafen" : "Fake Deafen"),
      active: () => jisr.settings.on,
      danger: true,
      options: true, // the arrow beside it, like Mute's and Deafen's
      onPress: () => void set(!jisr.settings.on),
    },
  ],
  commands: [{ name: "fd", description: "Fake deafen on or off", run: (a) => set(a === "on" ? true : a === "off" ? false : !jisr.settings.on) }],
  send: {
    4(s) {
      real = { ...s };
      if (s.channel_id && jisr.settings.on) return mask(s);
    },
  },
  events: {
    VOICE_STATE_UPDATE: mine,
    VOICE_STATE_UPDATE_BATCH: (d) => ({ ...d, voice_states: (d.voice_states ?? []).map(mine) }),
  },
  stop() {
    if (real?.channel_id && jisr.settings.on) jisr.send(4, real);
  },
});
