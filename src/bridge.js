// Vòm: thêm sự kiện vào Google Calendar của bạn.
// Đoạn này có khóa riêng của máy bạn, đừng gửi cho ai.
const KEY = '{KEY}';

function doPost(e) {
  let r;
  try {
    const q = JSON.parse(e.postData.contents);
    r = q.key === KEY ? run(q) : { error: 'key' };
  } catch (x) {
    r = { error: String(x) };
  }
  return ContentService.createTextOutput(JSON.stringify(r)).setMimeType(ContentService.MimeType.JSON);
}

function run(q) {
  const calendar = CalendarApp.getDefaultCalendar();
  if (q.do === 'add') {
    // Gửi lại vì mạng chập chờn thì không ghi hai lần.
    const done = CacheService.getScriptCache();
    const lock = LockService.getScriptLock();
    lock.waitLock(20000);
    try {
      if (!done.get(q.id)) {
        calendar.createEvent(q.title, new Date(q.start), new Date(q.end));
        done.put(q.id, '1', 120);
      }
    } finally {
      lock.releaseLock();
    }
  }
  return { ok: true };
}
