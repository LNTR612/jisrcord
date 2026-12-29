// Something over the servers.
{
  const numbers = new Map(), numbered = (fn) => (numbers.has(fn) || numbers.set(fn, `element-${numbers.size + 1}`), numbers.get(fn));
  api.ServerList = { ServerListRenderPosition: { Above: 0, In: 1 }, addServerListElement: (_, render) => void core.ui.serverList.add(numbered(render), () => core.face(render())), removeServerListElement: (_, render) => core.ui.serverList.remove(numbered(render)) };
}
