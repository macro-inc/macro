/**
 * The header that names the wake a request belongs to: the wake id, the same
 * on every request of the wake, whatever its provider. The harness stamps a
 * model call on that wake by its own clock, and reads it off a work-log row.
 */
export const wakeHeader = 'x-macro-agent-session-id';
