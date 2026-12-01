import type { ConnectedHarness } from '@app/features/settings/core/agent-draft';

/** Where a new agent runs, as the short create form offers it. */
export type NewAgentRuns = 'macro' | 'cursor' | 'machine';

export const NEW_AGENT_RUNS: readonly NewAgentRuns[] = [
  'macro',
  'cursor',
  'machine',
];

/**
 * The runtime behind each choice, or nothing when it is not set up: Macro is
 * always there, Cursor once it is connected, and the first paired machine.
 * A team's Macro computers are chosen in the full editor.
 */
export function newAgentRunsHarness(
  runs: NewAgentRuns,
  harnesses: readonly ConnectedHarness[]
): ConnectedHarness | undefined {
  if (runs === 'macro')
    return harnesses.find((harness) => harness.id === 'in-memory');
  if (runs === 'cursor')
    return harnesses.find((harness) => harness.id === 'cursor');
  return harnesses.find(
    (harness) => harness.kind === 'macrod' && !harness.computer
  );
}
