import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { EntityProperty } from '@property/types';
import { describe, expect, it } from 'vitest';
import { projectGroupMoveValue } from './project-group-move';

const DANA = 'macro|dana@example.com';
const AGENT_A = 'bot|00000000-0000-0000-0000-00000000000a';
const AGENT_B = 'bot|00000000-0000-0000-0000-00000000000b';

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
  value: ids.map((entity_id) => ({ entity_id, entity_type: 'USER' })),
});

const savedIds = (value: ReturnType<typeof projectGroupMoveValue>) =>
  value?.valueType === 'ENTITY'
    ? value.refs?.map((ref) => ref.entity_id)
    : undefined;

describe("dragging a project to an assignee's group", () => {
  it("replaces the project's agent when it lands on another agent's group", () => {
    expect(
      savedIds(
        projectGroupMoveValue([assignees(DANA, AGENT_A)], 'assignee', {
          id: 'project',
          fromGroup: DANA,
          toGroup: AGENT_B,
        })
      )
    ).toEqual([AGENT_B]);
    expect(
      savedIds(
        projectGroupMoveValue([assignees(DANA, AGENT_A)], 'assignee', {
          id: 'project',
          fromGroup: AGENT_A,
          toGroup: AGENT_B,
        })
      )
    ).toEqual([DANA, AGENT_B]);
  });

  it("keeps the project's agent when it lands on a person's group", () => {
    expect(
      savedIds(
        projectGroupMoveValue([assignees(DANA, AGENT_A)], 'assignee', {
          id: 'project',
          fromGroup: DANA,
          toGroup: 'macro|sam@example.com',
        })
      )
    ).toEqual([AGENT_A, 'macro|sam@example.com']);
  });
});
