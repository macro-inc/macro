import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import { describe, expect, it } from 'vitest';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { EntityProperty } from '../types';
import {
  addedAgentId,
  agentRowHint,
  assignedAgentId,
  needsProjectAgentConfirmation,
  splitAssignees,
  withAtMostOneAgent,
  withOneAgentPicked,
  withPeopleOnly,
} from './agent-assignee';

const DANA = 'macro|dana@example.com';
const TEAMMATE = 'macro|teammate-agent@example.invalid';
const BID = 'bot|00000000-0000-0000-0000-0000000000b1';
const RESEARCH = 'bot|00000000-0000-0000-0000-0000000000r2';

const refs = (...ids: string[]): EntityReference[] =>
  ids.map((entity_id) => ({ entity_id, entity_type: 'USER' }));

const assignees = (...ids: string[]): EntityProperty => ({
  propertyId: 'assignees',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  displayName: 'Assignees',
  isMultiSelect: true,
  specificEntityType: 'USER',
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  value: ids.length > 0 ? refs(...ids) : null,
});

describe('splitting Assignees into people and the agent', () => {
  it('counts hosted teammates as people and keeps each side in order', () => {
    expect(splitAssignees(refs(BID, DANA, TEAMMATE, RESEARCH))).toEqual({
      people: refs(DANA, TEAMMATE),
      agents: refs(BID, RESEARCH),
    });
  });

  it('gives the people pill the people alone and the agent pill the first agent', () => {
    const both = assignees(DANA, BID);
    expect(withPeopleOnly(both)).toMatchObject({ value: refs(DANA) });
    expect(assignedAgentId(both)).toBe(BID);
    expect(withPeopleOnly(assignees(BID))).toMatchObject({ value: null });
    expect(assignedAgentId(assignees(DANA))).toBeUndefined();
  });
});

describe('a pick in the Assignees menu', () => {
  it('replaces the agent there and keeps the people, in one selection', () => {
    expect([
      ...withOneAgentPicked(
        new Set([DANA, BID]),
        new Set([DANA, BID, RESEARCH])
      ),
    ]).toEqual([DANA, RESEARCH]);
  });

  it('unassigns the current agent when it is picked again', () => {
    expect([
      ...withOneAgentPicked(new Set([DANA, BID]), new Set([DANA])),
    ]).toEqual([DANA]);
  });

  it('keeps the first agent of a starting set of assignees', () => {
    expect(withAtMostOneAgent([BID, DANA, RESEARCH])).toEqual([BID, DANA]);
  });

  it('leaves a legacy pair of agents alone while only people change', () => {
    expect([
      ...withOneAgentPicked(
        new Set([BID, RESEARCH]),
        new Set([BID, RESEARCH, DANA])
      ),
    ]).toEqual([BID, RESEARCH, DANA]);
  });
});

describe("an agent row's hint", () => {
  const nameOf = (id: string) => (id === BID ? 'Bid Assistant' : 'Research');

  it('says the assigned agent works automatically and another replaces it', () => {
    const selected = new Set([DANA, BID]);
    expect(agentRowHint(BID, selected, nameOf)).toEqual({ kind: 'works' });
    expect(agentRowHint(RESEARCH, selected, nameOf)).toEqual({
      kind: 'replaces',
      names: ['Bid Assistant'],
    });
  });

  it('says nothing while no agent is assigned', () => {
    expect(agentRowHint(BID, new Set([DANA]), nameOf)).toBeUndefined();
  });
});

describe("confirming a project's new agent", () => {
  const change = (
    before: string[],
    after: string[],
    liveTaskCount: number | undefined,
    host: 'TASK' | 'INITIATIVE' = 'INITIATIVE'
  ) =>
    needsProjectAgentConfirmation({
      host,
      before: refs(...before),
      after: refs(...after),
      liveTaskCount,
    });

  it('asks when a project with live tasks gets a new agent', () => {
    expect(change([DANA], [DANA, BID], 3)).toBe(true);
    expect(change([BID], [RESEARCH], 1)).toBe(true);
    // A failed count still asks.
    expect(change([], [BID], undefined)).toBe(true);
  });

  it('does not ask without tasks, without a new agent, or for a task', () => {
    expect(change([], [BID], 0)).toBe(false);
    expect(change([BID], [BID, DANA], 3)).toBe(false);
    expect(change([BID], [], 3)).toBe(false);
    expect(change([], [BID], 3, 'TASK')).toBe(false);
  });

  it('names the agent a write adds', () => {
    expect(addedAgentId(refs(DANA), refs(DANA, BID))).toBe(BID);
    expect(addedAgentId(refs(BID), refs(BID, DANA))).toBeUndefined();
  });
});
