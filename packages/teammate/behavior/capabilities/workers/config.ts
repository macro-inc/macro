/** The workers area's settings: names, ids, intervals and limits, in one place. */

/** The owner of the area's state directories. */
export const owner = 'workers';

/** The log stream every worker start, stop and watch is recorded in: opaque ids and outcomes only. */
export const logStream = 'workers';

/**
 * Macro's own coding agent, Macro Coder: it works in a sandbox Macro runs, far
 * from this computer and its secrets. The id is the system bot's
 * (`MACRO_CODER_BOT_ID` in `crates/bot_id`), the same in every deployment.
 */
export const coderBotId = '00000000-0000-0000-0000-00000000a9e7';

/**
 * How many workers may run at once. A worker is a coding session billed to
 * the agent's account, and each one's updates are a wake: two is enough to
 * keep work moving, and few enough that a confused agent can't run up a bill.
 */
export const maxLive = 2;

/** The schedule that checks on the workers while any is running. */
export const watchSchedule = 'workers-watch';
export const watchEvery = '2m';

/** How often, and how patiently, a start that may have failed is checked for. */
export const confirm = { attempts: 3, firstWaitMs: 1_000 };

/** The longest part of a worker's last reply a wake quotes; the rest is in the session. */
export const replyChars = 2_000;

/** What the watch records for a worker whose end it has told: it is never looked at again. */
export const endedMark = 'ended';

/**
 * A worker the watch has never seen, no longer running and started longer
 * ago than this, ended while nobody kept track (the agent's run state was
 * lost): it is put away without news.
 */
export const forgetUnseenAfterMinutes = 60;

/**
 * How long a new worker counts as starting: its start registers it as the
 * agent's work only after the session exists, so until then not being
 * registered doesn't mean it ended.
 */
export const startGraceMinutes = 10;

/**
 * How long after its start a worker the start left unlinked is still
 * linked by the watch; later, it is an old start, and only reported.
 */
export const adoptWithinMinutes = 60;
