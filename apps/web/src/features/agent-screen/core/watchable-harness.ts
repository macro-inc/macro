/** What `watchableHarnessId` reads of a harness. */
export type ListedHarness = {
  id: string;
  team_agent_user_id?: string | null;
  access?: string | null;
};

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
  if (!harness?.access || harness.access === 'none') return undefined;
  return harness.id;
}
