/**
 * The schedules the job runner owns, by name, so other areas leave them
 * alone. Jobs themselves are not schedules: they are digests.
 */

/** A check on a running job that may have gone quiet: `quiet-job-<job id>`. */
export const quietPrefix = 'quiet-job-';
/** The standing scan, in case a change to the job files went unseen. */
export const scanSchedule = 'jobs-scan';
/** Whether the job runner owns this schedule. */
export const ownedByJobs = (name: string): boolean =>
  name === scanSchedule || name.startsWith(quietPrefix);
