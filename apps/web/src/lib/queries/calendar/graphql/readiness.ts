// Whether a host has answered a calendar read yet. Until it has, concurrent
// viewports share its first read (`askCalendarRange`), and once the read
// deadline passes they read the server until that read answers.
const answeredHosts = new WeakSet<object>();

export function markCalendarCacheAnswered(host: object): void {
  answeredHosts.add(host);
}

export function calendarCacheAnswered(host: object): boolean {
  return answeredHosts.has(host);
}

// Viewports the server has answered without the cache on this page. Each one
// shows the server's state at that moment, which a week the cache covered
// earlier can predate.
let directAnswers = 0;

/** Records a viewport the server answered rather than the cache. */
export function recordCalendarDirectAnswer(): void {
  directAnswers += 1;
}

/** How many viewports the server has answered without the cache so far. */
export function calendarDirectAnswers(): number {
  return directAnswers;
}
