// @version 1.1.0
// @native libmono_voices.so
const RINGS = '<path d="M8.5 5a7 7 0 1 0 0 14a7 7 0 0 0 0-14Zm0 2a5 5 0 1 1 0 10a5 5 0 0 1 0-10Z"/><path d="M15.5 5a7 7 0 1 0 0 14a7 7 0 0 0 0-14Zm0 2a5 5 0 1 1 0 10a5 5 0 0 1 0-10Z"/>';
const on = () => jisr.storage.get("mono") === true;
const tell = () => jisr.native({ call: "mono_voices_set", arg: on() ? "\u0001" : "\u0000" });
jisr.plugin({
  buttons: [{ id: "mono", place: "titlebar", icon: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g fill-rule="evenodd">${RINGS}</g></svg>`, label: () => (on() ? "Hear friends in stereo" : "Hear friends in mono"), active: on, onPress() { jisr.storage.set("mono", !on()); tell(); } }],
  start: tell,
});
