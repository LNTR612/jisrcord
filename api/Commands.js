// Commands in Discord's own `/` list.
{
  api.Commands = {
    registerCommand: (command) => void core.commands.register(command), unregisterCommand: (name) => core.commands.unregister(name),
    sendBotMessage: (channel, message) => core.messages.sendBotMessage(channel, message),
    findOption: core.commands.findOption, generateId: core.commands.generateId, prepareOption: core.commands.prepareOption,
    OptionalMessageOption: core.commands.OptionalMessageOption, RequiredMessageOption: core.commands.RequiredMessageOption,
    ApplicationCommandType: core.commands.ApplicationCommandType, ApplicationCommandInputType: core.commands.ApplicationCommandInputType, ApplicationCommandOptionType: core.commands.ApplicationCommandOptionType,
  };
}
