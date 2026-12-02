import {
  type ConnectedHarness,
  IN_MEMORY_HARNESS,
} from '@app/features/settings/core/agent-draft';
import { describe, expect, it } from 'vitest';
import { newAgentRunsHarness } from './new-agent';

const CURSOR: ConnectedHarness = {
  id: 'cursor',
  name: 'Cursor',
  kind: 'builtin',
  allowPermissionBypass: true,
  target: { harness: 'cursor' },
};
const COMPUTER: ConnectedHarness = {
  id: 'computer-1',
  name: 'Agent Box',
  kind: 'macrod',
  allowPermissionBypass: true,
  target: { harness: 'macrod', harnessId: 'computer-1' },
  computer: true,
};
const MACHINE: ConnectedHarness = {
  id: 'machine-1',
  name: 'Mac',
  kind: 'macrod',
  allowPermissionBypass: false,
  target: { harness: 'macrod', harnessId: 'machine-1' },
};

describe('newAgentRunsHarness', () => {
  it('always offers Macro', () => {
    expect(newAgentRunsHarness('macro', [IN_MEMORY_HARNESS])).toBe(
      IN_MEMORY_HARNESS
    );
  });

  it('offers Cursor and a machine only once they are set up', () => {
    expect(newAgentRunsHarness('cursor', [IN_MEMORY_HARNESS])).toBeUndefined();
    expect(newAgentRunsHarness('machine', [IN_MEMORY_HARNESS])).toBeUndefined();
    expect(newAgentRunsHarness('cursor', [IN_MEMORY_HARNESS, CURSOR])).toBe(
      CURSOR
    );
  });

  it('picks the first paired machine, never a Macro computer', () => {
    expect(
      newAgentRunsHarness('machine', [IN_MEMORY_HARNESS, COMPUTER, MACHINE])
    ).toBe(MACHINE);
    expect(
      newAgentRunsHarness('machine', [IN_MEMORY_HARNESS, COMPUTER])
    ).toBeUndefined();
  });
});
