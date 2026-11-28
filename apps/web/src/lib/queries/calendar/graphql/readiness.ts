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

// Viewports REST has answered on this page. Each one shows the server's state
// at that moment, which a week the cache covered earlier can predate.
let restAnswers = 0;

/** Records a viewport answered from REST rather than the cache. */
export function recordCalendarRestAnswer(): void {
  restAnswers += 1;
}

/** How many viewports REST has answered on this page so far. */
export function calendarRestAnswers(): number {
  return restAnswers;
}
