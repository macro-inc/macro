/**
 * Retimes one of the teammate's own schedules (its heartbeat, a digest, a
 * check-in) within the base limits. The skill only proposes: the agent's
 * process checks the spacing and the rate limits, makes the change, and
 * logs it either way.
 */
import { z } from 'zod';
import { blocked, stop } from '../../behavior/capabilities/skills/outcome.ts';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import guidance from './guidance.md' with { type: 'text' };

export const tuneSchedules = skill({
  name: 'tune-schedules',
  version: 1,
  useWhen:
    'Use when you want one of your own schedules (your heartbeat, a digest, a check-in) to fire more or less often, or at other times.',
  input: z.object({
    /** The schedule's name, as listSchedules shows it: `tick` is your heartbeat. */
    schedule: z.string().min(1),
    /** Its new timing: a length of time (`every: "45m"`) or a wall-clock rule (`rule: "FREQ=DAILY;BYHOUR=9;BYMINUTE=0"`). */
    change: z.union([
      z.strictObject({ every: z.string().min(1) }),
      z.strictObject({ rule: z.string().min(1), tz: z.string().optional() }),
    ]),
    /** One sentence: why. */
    why: z.string().min(1).max(300),
    /** The run that led here: `wake <id>` or `reflection <id>`. */
    cause: z.string().min(1),
  }),
  output: z.object({
    changeId: z.string(),
    schedule: z.string(),
    when: z.string(),
  }),
  needs: { self: ['read', 'propose'] },
  guidance,
  run: async (s, { schedule, change, why, cause }) => {
    const applied = await s.self.propose({
      kind: 'schedule',
      name: schedule,
      timing: change,
      why,
      cause,
    });
    if (applied.kind === 'refused') throw stop(blocked(applied.reason));
    const now = (await s.self.schedules()).find(
      (view) => view.name === schedule
    );
    return {
      changeId: applied.id,
      schedule,
      when: now?.when ?? '',
    };
  },
});
