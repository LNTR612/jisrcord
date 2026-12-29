// Changes or stops messages before they are sent or edited.
{
  const hooks = (add) => { const off = new Map(); return { add: (fn) => (off.set(fn, add(fn)), fn), remove: (fn) => { const stop = off.get(fn); stop?.(); return off.delete(fn); } }; };
  const send = hooks((fn) => core.messages.onBeforeSend(fn)), edit = hooks((fn) => core.messages.onBeforeEdit(fn));
  api.MessageEvents = {
    addMessagePreSendListener: send.add, removeMessagePreSendListener: send.remove, addMessagePreEditListener: edit.add, removeMessagePreEditListener: edit.remove,
    addMessageClickListener: lacks("MessageEvents.addMessageClickListener"), removeMessageClickListener: () => false,
  };
}
