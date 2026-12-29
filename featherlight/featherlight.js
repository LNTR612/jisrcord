// @version 1.1.0
// @default on
// @native libfeatherlight.so
const rate = (v, other) => Math.round(Math.min(240, Math.max(5, Number(v) || other)));
const tell = () => jisr.native({ call: "featherlight_set", arg: `${rate(jisr.settings.front, 60)} ${rate(jisr.settings.behind, 30)} ${jisr.settings.trim ? 1 : 0}` });
jisr.plugin({
  settings: {
    front: { type: "slider", title: "Frames per second in Discord", description: "وأنت تستخدمه", default: 60, min: 10, max: 240, onChange: tell },
    behind: { type: "slider", title: "Frames per second behind other apps", description: "وأنت في لعبة أو برنامج ثاني", default: 30, min: 5, max: 120, onChange: tell },
    trim: { type: "switch", title: "Give memory back", description: "يرجع الرام اللي ما يستخدمه", default: true, onChange: tell },
  },
  start: tell,
});
