// A banner at the top of Discord.
api.Notices = { showNotice: core.notices.show, popNotice: core.notices.pop, dismissNotice: core.notices.dismiss, nextNotice: core.notices.current, get currentNotice() { return core.notices.current(); }, get noticesQueue() { return core.notices.list(); }, NoticeColors: core.notices.NoticeColors };
