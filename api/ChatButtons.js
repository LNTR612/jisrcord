// Buttons in the message box. `render` answers { tooltip, icon, onClick, color, active }.
api.ChatButtons = { addChatBarButton: (id, render, icon) => void core.ui.chatBox.add(id, () => ({ icon, ...core.face(render()) })), removeChatBarButton: (id) => core.ui.chatBox.remove(id) };
