// @version 1.0.0
// Discord pauses Spotify after about half a minute of sound from the microphone. Jisr's pages
// keep it from doing so, and give that back when this is turned off. No restart is needed.
jisr.plugin({ start: () => jisr.native({ tweak: "spotify" }) });
