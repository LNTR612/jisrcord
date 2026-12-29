// Last: hands the plugin `api`, with every module here in it, and `definePlugin`.
globalThis.api = Object.freeze({ ...api, definePlugin: core.definePlugin, OptionType: core.OptionType, RestAPI: core.RestAPI, stores: core.stores, modals: core.ui.modals });
globalThis.definePlugin = core.definePlugin;
delete globalThis.core;
