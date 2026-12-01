import { jobOf } from '../../capabilities/later/index.ts';
import {
  jobsSection,
  type SteerNeeds,
} from '../../capabilities/steer/index.ts';
import type { Section } from './prompt.ts';

/** Every wake knows which tasks are running now, so a message about one reaches it instead of a guess. A task's own run isn't shown itself. */
export const showJobs: Section<SteerNeeds> = async (
  { wake, add },
  { steer }
) => {
  const own = jobOf(wake.event)?.taskId;
  const text = jobsSection(
    (await steer.running.all()).filter(({ job }) => job?.taskId !== own)
  );
  if (text !== undefined) add(text);
};
