/**
 * Which agents have a permissions policy. An agent teammate is a member
 * people message, not an agent, so it has none: an agent that runs on an
 * agent teammate's computer is that teammate, and gets no Permissions
 * section, can't be followed, and the API refuses its policy too.
 */

/** The runtimes the viewer can see, as the harness list gives them. */
export type PolicyHarness = {
  id: string;
  team_agent_user_id?: string | null;
};

/**
 * Whether an agent running on `harnessId` may have a policy. Until the
 * harness list loads (`undefined`), an agent on a registered runtime
 * doesn't: it may be a teammate's.
 */
export function hasPermissionsPolicy(
  harnessId: string | null | undefined,
  harnesses: readonly PolicyHarness[] | undefined
): boolean {
  if (!harnessId) return true;
  if (!harnesses) return false;
  const harness = harnesses.find((candidate) => candidate.id === harnessId);
  return !harness?.team_agent_user_id;
}
