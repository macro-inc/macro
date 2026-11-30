import { ThrownResultError } from '@core/util/result';
import { describe, expect, it } from 'vitest';
import {
  addAgentStage,
  addedAgentProgress,
  addRefusal,
  findCreatedAgent,
} from './team-agent-add';

describe('addedAgentProgress', () => {
  const ada = { userId: 'ada', status: 'provisioning' as const };

  it('waits while the computer is set up and the agent starts', () => {
    expect(addedAgentProgress([ada], 'ada')).toBe('waiting');
    expect(addedAgentProgress([{ ...ada, status: 'starting' }], 'ada')).toBe(
      'waiting'
    );
    // A computer that stopped answering comes back by itself.
    expect(addedAgentProgress([{ ...ada, status: 'unhealthy' }], 'ada')).toBe(
      'waiting'
    );
  });

  it('stops at a started computer when the wait ends there', () => {
    expect(
      addedAgentProgress([{ ...ada, status: 'starting' }], 'ada', 'computer_up')
    ).toBe('online');
    expect(addedAgentProgress([ada], 'ada', 'computer_up')).toBe('waiting');
  });

  it('is online once the agent reported itself running', () => {
    expect(addedAgentProgress([{ ...ada, status: 'running' }], 'ada')).toBe(
      'online'
    );
  });

  it('reads a released or vanished agent as gone', () => {
    expect(addedAgentProgress([{ ...ada, status: 'released' }], 'ada')).toBe(
      'gone'
    );
    expect(addedAgentProgress([], 'ada')).toBe('gone');
  });

  it('reads a failed computer as failed', () => {
    expect(addedAgentProgress([{ ...ada, status: 'failed' }], 'ada')).toBe(
      'failed'
    );
  });
});

describe('addRefusal', () => {
  const refused = (code: string) =>
    addRefusal(new ThrownResultError([{ code, message: code }]));

  it('reads a declined card and a full size as their own states', () => {
    expect(refused('PAYMENT_DECLINED')).toEqual({ kind: 'declined' });
    expect(refused('NO_ROOM')).toEqual({ kind: 'no_room' });
  });

  it('names the other refusals, and anything else as unknown', () => {
    expect(refused('INVITE_IN_PROGRESS')).toEqual({
      kind: 'refused',
      reason: 'in_progress',
    });
    expect(refused('SOMETHING_NEW')).toEqual({
      kind: 'refused',
      reason: 'unknown',
    });
    expect(addRefusal(new Error('network'))).toEqual({
      kind: 'refused',
      reason: 'unknown',
    });
  });
});

describe('a status this build does not know', () => {
  it('keeps waiting, so the dialog falls back to the slow path', () => {
    const unknown = JSON.parse('{"userId":"ada","status":"hibernating"}');
    expect(addedAgentProgress([unknown], 'ada')).toBe('waiting');
  });
});

describe('addAgentStage', () => {
  it('is the purchase until a computer is bought', () => {
    expect(addAgentStage(undefined)).toBe('purchase');
    expect(addAgentStage({ status: 'provisioning' })).toBe('purchase');
  });

  it('starts the computer, then the agent, which is Ready only once it reports online', () => {
    const bought = { computerId: 'computer-1' };
    expect(addAgentStage({ ...bought, status: 'provisioning' })).toBe(
      'computer'
    );
    expect(addAgentStage({ ...bought, status: 'starting' })).toBe('agent');
    expect(addAgentStage({ ...bought, status: 'unhealthy' })).toBe('agent');
  });
});

describe('findCreatedAgent', () => {
  const startedAt = Date.parse('2026-11-30T16:22:03Z');
  const agent = (name: string, createdAt: string) => ({ name, createdAt });

  it('finds the newest agent with the name made since the create started', () => {
    expect(
      findCreatedAgent(
        [
          agent('Ada', '2026-11-29T10:00:00Z'),
          agent('Ada', '2026-11-30T16:22:04Z'),
          agent('Grace', '2026-11-30T16:22:05Z'),
        ],
        { name: 'Ada', startedAt }
      )
    ).toEqual(agent('Ada', '2026-11-30T16:22:04Z'));
  });

  it('allows for a server clock a little behind, and finds nothing when the create made no agent', () => {
    expect(
      findCreatedAgent([agent('Ada', '2026-11-30T16:21:30Z')], {
        name: 'Ada',
        startedAt,
      })
    ).toBeDefined();
    expect(
      findCreatedAgent([agent('Ada', '2026-11-30T16:00:00Z')], {
        name: 'Ada',
        startedAt,
      })
    ).toBeUndefined();
  });
});
