// @version 1.0.0
// @permissions gateway messages
//
// The permissions, only the ones you use:
//   gateway   events, jisr.state, jisr.send, jisr.emit     messages  beforeMessage, beforeEdit
//   requests  watch or answer the app's own API requests   rest      call Discord's API as you
//   fetch     call other sites
jisr.plugin({
  settings: { word: { type: "text", title: "Word", description: "تتبدل قبل الإرسال", default: "brb" } }, // text lines number slider select switch button
  // Drawn by the plugin itself. place: account (beside Mute), servers, titlebar, composer, message-bar (over a message)… More in PLUGINS.md
  buttons: [{ id: "hi", place: "titlebar", icon: jisr.assets.icon("Star"), color: "#ffaa00", label: "Say hi", options: true, onPress: () => jisr.toast("Hi!") }],
  commands: [{ name: "hello", description: "[name]", run: (args) => `Hi ${args || jisr.state.me().username}` }], // //hello in any chat. With slash: true it is in Discord's own / list
  beforeMessage(m) {
    m.content = m.content.replaceAll(jisr.settings.word, "be right back"); // return false to stop it
  },
  events: {
    // Any gateway event. Return an object to change it, false to hide it from Discord.
    VOICE_STATE_UPDATE(s) {
      if (s.channel_id) console.log(s.user_id, "is in", s.channel_id);
    },
  },
});
