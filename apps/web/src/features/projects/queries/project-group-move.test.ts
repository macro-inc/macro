import { describe, expect, it, vi } from 'vitest';
import { confirmAgentGroupMove } from './project-group-move';

const AGENT = 'bot|00000000-0000-0000-0000-000000000001';
const OTHER = 'bot|00000000-0000-0000-0000-000000000002';

function asks(answer: boolean, taskCount: number | undefined) {
  return {
    projectName: 'Launch',
    agentName: () => 'Bid Assistant',
    taskCount: vi.fn(async () => taskCount),
    confirm: vi.fn(async () => answer),
  };
}

describe('confirmAgentGroupMove', () => {
  it('asks before a project with tasks joins an agent’s group, and Cancel keeps it', async () => {
    const cancel = asks(false, 3);
    await expect(
      confirmAgentGroupMove(
        'agent',
        { id: 'project', fromGroup: '', toGroup: AGENT },
        cancel
      )
    ).resolves.toBe(false);
    expect(cancel.confirm).toHaveBeenCalledWith({
      agentName: 'Bid Assistant',
      projectName: 'Launch',
      taskCount: 3,
    });

    const add = asks(true, 3);
    await expect(
      confirmAgentGroupMove(
        'agent',
        { id: 'project', fromGroup: OTHER, toGroup: AGENT },
        add
      )
    ).resolves.toBe(true);
    expect(add.confirm).toHaveBeenCalledOnce();
  });

  it('moves without asking to No agent, for a project without tasks, or in other groupings', async () => {
    const none = asks(false, 3);
    await expect(
      confirmAgentGroupMove(
        'agent',
        { id: 'project', fromGroup: AGENT, toGroup: '' },
        none
      )
    ).resolves.toBe(true);
    const empty = asks(false, 0);
    await expect(
      confirmAgentGroupMove(
        'agent',
        { id: 'project', fromGroup: '', toGroup: AGENT },
        empty
      )
    ).resolves.toBe(true);
    const status = asks(false, 3);
    await expect(
      confirmAgentGroupMove(
        'status',
        { id: 'project', fromGroup: 'a', toGroup: 'b' },
        status
      )
    ).resolves.toBe(true);
    for (const unasked of [none, empty, status])
      expect(unasked.confirm).not.toHaveBeenCalled();
    expect(none.taskCount).not.toHaveBeenCalled();
  });
});
