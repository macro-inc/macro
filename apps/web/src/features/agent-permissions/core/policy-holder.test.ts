import { describe, expect, it } from 'vitest';
import { hasPermissionsPolicy } from './policy-holder';

const HARNESSES = [
  { id: 'laptop' },
  { id: 'team-computer', team_agent_user_id: null },
  { id: 'teammate-computer', team_agent_user_id: 'macro|tom@agents.invalid' },
];

describe('hasPermissionsPolicy', () => {
  it('gives an agent in Macro, Cursor or on a person’s runtime a policy', () => {
    expect(hasPermissionsPolicy(undefined, HARNESSES)).toBe(true);
    expect(hasPermissionsPolicy('laptop', HARNESSES)).toBe(true);
    expect(hasPermissionsPolicy('team-computer', HARNESSES)).toBe(true);
  });

  it('gives an agent teammate no policy', () => {
    expect(hasPermissionsPolicy('teammate-computer', HARNESSES)).toBe(false);
  });

  it('waits for the harness list before giving a runtime’s agent a policy', () => {
    expect(hasPermissionsPolicy('laptop', undefined)).toBe(false);
    expect(hasPermissionsPolicy(undefined, undefined)).toBe(true);
  });

  it('keeps a policy for a runtime the list no longer has', () => {
    expect(hasPermissionsPolicy('gone', HARNESSES)).toBe(true);
  });
});
