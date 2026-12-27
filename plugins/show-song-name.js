// @version 1.0.0
// @permissions gateway
jisr.plugin({ events: { PRESENCE_UPDATE(p) {
  if (!p.activities?.some((a) => a.name === "Spotify" && a.details)) return;
  return { ...p, activities: p.activities.map((a) => (a.name === "Spotify" && a.details ? { ...a, name: a.details } : a)) };
} } });
