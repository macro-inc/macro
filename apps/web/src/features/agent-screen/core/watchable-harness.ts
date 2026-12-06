import type { Harness } from '@service-storage/client';
import { match } from 'ts-pattern';

/** What `watchableHarnessId` reads of a harness. */
export type ListedHarness = Pick<
  Harness,
  'id' | 'team_agent_user_id' | 'access'
>;

/** Whether the viewer's role on a computer lets it watch the screen. */
function watches(access: Harness['access']): boolean {
  return match(access)
    .with('owner', 'user', 'read', () => true)
    .with('none', () => false)
    .exhaustive();
}

/**
 * The harness of the agent teammate `userId`, when the viewer may watch its
 * screen (any access but none). None for people, for agents without a
 * computer, and for a removed agent (`removed`: its account deactivated),
 * which has nothing left to watch.
 */
export function watchableHarnessId(
  harnesses: readonly ListedHarness[],
  userId: string,
  removed: boolean
): string | undefined {
  if (removed) return undefined;
  const harness = harnesses.find((each) => each.team_agent_user_id === userId);
  if (!harness || !watches(harness.access)) return undefined;
  return harness.id;
}
