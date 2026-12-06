import { MACRO_AGENT_BOT_ID } from '@core/constant/macroAgent';
import { buildAgentDefaultProperty } from '@entity/extractors-property/property-helpers';
import { describe, expect, it } from 'vitest';
import type { Property } from '../types';
import { withApiValues } from '../utils/transforms';
import {
  agentIdOf,
  agentRowDetail,
  agentValue,
  drawsAgentGlyph,
  needsProjectAgentConfirm,
  nextAgent,
  peopleValue,
} from './agent-field';

const person = 'macro|person@example.com';
const teammate = 'macro|teammate@example.com';
const agentA = 'bot|00000000-0000-0000-0000-00000000000a';
const agentB = 'bot|00000000-0000-0000-0000-00000000000b';

const user = (entity_id: string) => ({
  entity_id,
  entity_type: 'USER' as const,
});

describe('the People-and-Agents split', () => {
  it('keeps agents out of Assignees', () => {
    expect(peopleValue([user(person), user(agentA), user(teammate)])).toEqual({
      valueType: 'ENTITY',
      refs: [user(person), user(teammate)],
    });
  });

  it('clears Assignees when only agents were picked', () => {
    expect(peopleValue([user(agentA)])).toEqual({
      valueType: 'ENTITY',
      refs: null,
    });
  });

  it('writes one agent to Agent, or clears it', () => {
    expect(agentValue(agentA)).toEqual({
      valueType: 'ENTITY',
      refs: [user(agentA)],
    });
    expect(agentValue(undefined)).toEqual({ valueType: 'ENTITY', refs: null });
  });

  it('replaces the agent with another, and clears it when picked again', () => {
    expect(nextAgent(undefined, agentA)).toBe(agentA);
    expect(nextAgent(agentA, agentB)).toBe(agentB);
    expect(nextAgent(agentA, agentA)).toBeUndefined();
  });

  it('says which agent a pick replaces', () => {
    const current = { id: agentA, name: 'Bid Assistant' };
    expect(agentRowDetail(agentB, current)).toEqual({
      kind: 'replaces',
      name: 'Bid Assistant',
    });
    expect(agentRowDetail(agentA, current)).toEqual({ kind: 'works' });
    expect(agentRowDetail(agentB, undefined)).toEqual({ kind: 'works' });
  });

  it("reads an Agent property's agent, ignoring anyone else", () => {
    const empty: Property = buildAgentDefaultProperty();
    expect(agentIdOf(empty)).toBeUndefined();
    expect(
      agentIdOf(
        withApiValues(empty, { valueType: 'ENTITY', refs: [user(agentB)] })
      )
    ).toBe(agentB);
    expect(
      agentIdOf(
        withApiValues(empty, { valueType: 'ENTITY', refs: [user(person)] })
      )
    ).toBeUndefined();
  });
});

describe('needsProjectAgentConfirm', () => {
  const project = { entityType: 'INITIATIVE', before: undefined };

  it('asks when a project with tasks gets an agent', () => {
    expect(
      needsProjectAgentConfirm({ ...project, after: agentA, taskCount: 3 })
    ).toBe(true);
  });

  it('asks when the agent is replaced, or the task count is unknown', () => {
    expect(
      needsProjectAgentConfirm({
        entityType: 'INITIATIVE',
        before: agentA,
        after: agentB,
        taskCount: 1,
      })
    ).toBe(true);
    expect(
      needsProjectAgentConfirm({
        ...project,
        after: agentA,
        taskCount: undefined,
      })
    ).toBe(true);
  });

  it('does not ask for an empty project, a cleared agent, or a task', () => {
    expect(
      needsProjectAgentConfirm({ ...project, after: agentA, taskCount: 0 })
    ).toBe(false);
    expect(
      needsProjectAgentConfirm({
        entityType: 'INITIATIVE',
        before: agentA,
        after: undefined,
        taskCount: 4,
      })
    ).toBe(false);
    expect(
      needsProjectAgentConfirm({
        entityType: 'TASK',
        before: undefined,
        after: agentA,
        taskCount: 4,
      })
    ).toBe(false);
  });
});

describe('drawsAgentGlyph', () => {
  it('draws an agent with no picture as the bare robot glyph', () => {
    expect(drawsAgentGlyph(agentA, undefined)).toBe(true);
    expect(drawsAgentGlyph(agentA, '')).toBe(true);
  });

  it('keeps the avatar for a pictured agent, a branded bot, or a person', () => {
    expect(drawsAgentGlyph(agentA, 'https://example.com/a.png')).toBe(false);
    expect(drawsAgentGlyph(`bot|${MACRO_AGENT_BOT_ID}`, undefined)).toBe(false);
    expect(drawsAgentGlyph(person, undefined)).toBe(false);
  });
});
