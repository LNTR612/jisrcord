export const showNotification = async ({ title, body }) => jisr.toast([title, body].filter(Boolean).join(": "));
export const Notifications = { showNotification };
