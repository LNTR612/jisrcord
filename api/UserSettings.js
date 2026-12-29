// The account's own Discord settings.
{
  const accountSetting = (group, name) => ({ getSetting: () => core.userSettings.getSetting(group, name), updateSetting: (value) => core.userSettings.updateSetting(group, name, value), useSetting: () => core.userSettings.getSetting(group, name), userSettingsAPIGroup: group, userSettingsAPIName: name });
  api.UserSettings = { getUserSetting: accountSetting, getUserSettingLazy: accountSetting };
}
