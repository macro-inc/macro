import { render, screen } from '@solidjs/testing-library';
import { describe, expect, it, vi } from 'vitest';

const owners = vi.hoisted(() => new Map<string, string>());

vi.mock('@queries/team-agents/agent-owner', () => ({
  useAgentOwnerId: (userId: () => string | undefined) => () =>
    owners.get(userId() ?? ''),
}));
vi.mock('@core/user', () => ({
  tryMacroId: (id: string) => id,
  getDisplayNameParts: (id: string) =>
    id === 'macro|wolf@example.com'
      ? { firstName: 'Wolf', lastName: 'Example', fullName: 'Wolf Example' }
      : id === 'macro|maya@example.com'
        ? { firstName: '', lastName: '', fullName: 'maya@example.com' }
        : {
            firstName: '',
            lastName: '',
            fullName: 'Bartholomew Maximilian Featherstonehaugh-Smythe',
          },
}));

const { AgentTag } = await import('./AgentTag');

describe('AgentTag', () => {
  it('names whose agent teammate it is, by the owner’s first name', () => {
    owners.set('macro|atlas@example.com', 'macro|wolf@example.com');
    render(() => <AgentTag userId="macro|atlas@example.com" />);
    expect(screen.getByText('Wolf’s Agent')).toBeTruthy();
  });

  it('falls back to the full name when there is no first name', () => {
    owners.set('macro|echo@example.com', 'macro|long@example.com');
    render(() => <AgentTag userId="macro|echo@example.com" />);
    expect(
      screen.getByText(
        'Bartholomew Maximilian Featherstonehaugh-Smythe’s Agent'
      )
    ).toBeTruthy();
  });

  it('uses the name part of an owner known only by their address', () => {
    owners.set('macro|ada@example.com', 'macro|maya@example.com');
    render(() => <AgentTag userId="macro|ada@example.com" />);
    expect(screen.getByText('maya’s Agent')).toBeTruthy();
  });

  it('stays a plain Agent tag for a bot or an account it can’t place', () => {
    render(() => <AgentTag userId="bot|123" />);
    expect(screen.getByText('Agent')).toBeTruthy();
    render(() => <AgentTag />);
    expect(screen.getAllByText('Agent')).toHaveLength(2);
  });
});
