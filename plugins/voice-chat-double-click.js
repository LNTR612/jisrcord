// @version 3.0.0
// @license GPL-3.0-or-later
// One press on a voice channel only opens it. Jisr's pages keep Discord from joining before it starts to:
// stopped on its way to Discord's servers, it would wait for a voice server for ever. No restart is needed.
jisr.plugin({ start: () => jisr.native({ tweak: "join-twice" }) });
