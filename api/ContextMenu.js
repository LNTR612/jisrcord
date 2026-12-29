// Rows in right-click menus.
{
  const MENUS = ["user-context", "channel-context", "guild-context", "gdm-context", "thread-context", "channel-category-context", "message"], everywhere = new Map();
  api.ContextMenu = {
    addContextMenuPatch: core.ui.contextMenus.addPatch, removeContextMenuPatch: core.ui.contextMenus.removePatch, findGroupChildrenByChildId: core.ui.contextMenus.findGroupChildrenByChildId,
    // The patch hears the menu's id first
    addGlobalContextMenuPatch(patch) { const own = MENUS.map((nav) => [nav, (children, props) => patch(nav, children, props)]); everywhere.set(patch, own); for (const [nav, fn] of own) core.ui.contextMenus.addPatch(nav, fn); },
    removeGlobalContextMenuPatch(patch) { for (const [nav, fn] of everywhere.get(patch) ?? []) core.ui.contextMenus.removePatch(nav, fn); return everywhere.delete(patch); },
  };
}
