/**
 * The schedules the job runner owns, by name, so other areas leave them
 * alone. Jobs themselves are not schedules: they are digests.
 */

/** A check on a running job that may have gone quiet: `quiet-job-<job id>`. */
export const quietPrefix = 'quiet-job-';
/** The standing scan, in case a change to the job files went unseen. */
export const scanSchedule = 'jobs-scan';
/**
 * Jobs from before digests were one-off schedules named `later-<id>`, with
 * quiet checks `quiet-later-<id>`. The boot after the update moves them into
 * digests; until then nobody else may fire them.
 */
export const legacyPrefix = 'later-';
export const legacyQuietPrefix = 'quiet-later-';

/** Whether the job runner owns this schedule. */
export const ownedByJobs = (name: string): boolean =>
  name === scanSchedule ||
  name.startsWith(quietPrefix) ||
  name.startsWith(legacyPrefix) ||
  name.startsWith(legacyQuietPrefix);
