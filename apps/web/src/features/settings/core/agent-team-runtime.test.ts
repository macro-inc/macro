import { describe, expect, it } from 'vitest';
import { runtimeServesTeam } from './agent-team-runtime';

describe('runtimeServesTeam', () => {
  it("runs team agents on Macro's own runtimes", () => {
    expect(runtimeServesTeam({ kind: 'builtin', teamIds: [] }, 'team-1')).toBe(
      true
    );
  });

  it('runs team agents only on a machine shared with that team', () => {
    const machine = { kind: 'macrod' as const, teamIds: ['team-2'] };
    expect(runtimeServesTeam(machine, 'team-2')).toBe(true);
    expect(runtimeServesTeam(machine, 'team-1')).toBe(false);
    expect(runtimeServesTeam(machine, undefined)).toBe(false);
    expect(runtimeServesTeam({ kind: 'macrod', teamIds: [] }, 'team-1')).toBe(
      false
    );
  });
});
