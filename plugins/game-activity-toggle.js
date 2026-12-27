// @version 1.0.0
// @permissions gateway
let last = null;
const hide = (p) => (jisr.settings.hidden ? { ...p, activities: (p.activities ?? []).filter((a) => a.type === 4) } : p); // 4 is the custom status
const push = () => last && jisr.send(3, hide(last));
jisr.plugin({
  settings: { hidden: { type: "switch", title: "Hide activity", description: "", default: false, onChange: push } },
  buttons: [{ id: "activity", place: "account", icon: "GameController", label: () => (jisr.settings.hidden ? "Show Activity" : "Hide Activity"), active: () => jisr.settings.hidden, danger: true, onPress() { jisr.settings.hidden = !jisr.settings.hidden; push(); } }],
  send: { 3: (p) => ((last = p), hide(p)) },
  stop: () => last && jisr.send(3, last),
});
