/** The flows area's prompts, filled: an optimize pass's task and a parked flow's. */
import { fill } from '../../prompt/fill.ts';
import type { ParkItem } from './engine.ts';
import optimizeTask from './optimize.md' with { type: 'text' };
import parkedRepairs from './parked-repairs.md' with { type: 'text' };
import parkedSignIn from './parked-sign-in.md' with { type: 'text' };

/** What an optimize pass is asked: it runs later, on its own, so it stands alone. */
export const optimizeBrief = (values: {
  readonly name: string;
  readonly goal: string;
  readonly records: string;
  readonly current: string;
  readonly optimizeId: string;
}): string => fill(optimizeTask, values);

/** The later task a parked flow becomes. */
export const parkedTask = (item: ParkItem): string =>
  fill(item.reason === 'human-sign-in' ? parkedSignIn : parkedRepairs, {
    name: item.flow,
    goal: item.goal,
    version: String(item.version),
  });
