export const ApplicationCommandInputType = { BUILT_IN: 0, BUILT_IN_TEXT: 1, BUILT_IN_INTEGRATION: 2, BOT: 3, PLACEHOLDER: 4 };
export const ApplicationCommandOptionType = { SUB_COMMAND: 1, SUB_COMMAND_GROUP: 2, STRING: 3, INTEGER: 4, BOOLEAN: 5, USER: 6, CHANNEL: 7, ROLE: 8, MENTIONABLE: 9, NUMBER: 10, ATTACHMENT: 11 };
export const ApplicationCommandType = { CHAT_INPUT: 1, USER: 2, MESSAGE: 3 };
export const OptionalMessageOption = { name: "message", description: "Message", type: 3 };
export const RequiredMessageOption = { name: "message", description: "Message", type: 3, required: true };
export const findOption = (args, name, fallback) => args.find((a) => a.name === name)?.value ?? fallback;
export const sendBotMessage = (channel, message) => jisr.reply(channel, [message.content, ...(message.embeds ?? []).map((e) => [e.title ?? e.rawTitle, e.description ?? e.rawDescription].filter(Boolean).join("\n"))].filter(Boolean).join("\n"));
