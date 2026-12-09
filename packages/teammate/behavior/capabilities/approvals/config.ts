/** The approvals area's settings: names and intervals, in one place. */

/** The owner of the area's state directories. */
export const owner = 'approvals';

/** Requests still waiting on people, in the run bucket. */
export const pendingFile = 'pending.json';

/** The log stream each ask and answer is recorded in: ids, dangers and outcomes, never the question. */
export const logStream = 'approvals';

/** The schedule that asks about pending requests while there are any: people answer in minutes. */
export const pollSchedule = 'approvals-answers';
export const pollEvery = '1m';

/** The longest question a request carries: it is shown quoted on a card. */
export const mostQuestion = 500;
