/** Where an agent runs, as far as team sharing is concerned. */
export type AgentRuntimeAccess = {
  kind: 'builtin' | 'macrod';
  /** The teams the machine is shared with; empty for built-in runtimes. */
  teamIds: readonly string[];
};

/**
 * Whether a team agent may run on this runtime. Macro's own runtimes run for
 * anyone; a machine must be shared with the whole team, or the server refuses
 * the agent (`ensure_harness_usable` in the bots service).
 */
export function runtimeServesTeam(
  runtime: AgentRuntimeAccess | undefined,
  teamId: string | undefined
): boolean {
  if (!runtime || runtime.kind === 'builtin') return true;
  return teamId !== undefined && runtime.teamIds.includes(teamId);
}
