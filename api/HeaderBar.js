// Buttons at the top, in the title bar.
api.HeaderBar = { addHeaderBarButton: (id, render, _, icon) => void core.ui.headerBar.add(id, () => ({ icon, ...core.face(render()) })), removeHeaderBarButton: (id) => core.ui.headerBar.remove(id) };
