// Buttons beside the microphone.
api.UserArea = { addUserAreaButton: (id, render, _, icon) => void core.ui.userArea.add(id, () => ({ icon, ...core.face(render()) })), removeUserAreaButton: (id) => core.ui.userArea.remove(id) };
