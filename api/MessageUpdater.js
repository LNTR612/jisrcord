// Draws a message again, with changes only you see.
api.MessageUpdater = { updateMessage: (channel, id, fields) => core.messages.updateMessage(channel, id, fields) };
