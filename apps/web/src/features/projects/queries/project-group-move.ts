import type { GanttGroupMove } from '@app/components/gantt/gantt-group-drag';
import { needsProjectAgentConfirm } from '@property/agent-field/agent-field';
import type { ProjectAgentConfirmation } from '@property/agent-field/confirm-project-agent';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property, PropertyApiValues } from '@property/types';
import type { ProjectListGroupBy } from '../primitives/project-collection';

export function projectGroupPropertyId(
  grouping: ProjectListGroupBy
): string | undefined {
  return {
    none: undefined,
    status: SYSTEM_PROPERTY_IDS.STATUS,
    priority: SYSTEM_PROPERTY_IDS.PRIORITY,
    assignee: SYSTEM_PROPERTY_IDS.ASSIGNEES,
    agent: SYSTEM_PROPERTY_IDS.AGENT,
  }[grouping];
}

/** A project has one agent: the destination replaces it. */
function agentMoveValue(
  property: Property | undefined,
  move: GanttGroupMove
): PropertyApiValues | undefined {
  const current =
    property?.valueType === 'ENTITY'
      ? (property.value?.[0]?.entity_id ?? '')
      : '';
  if (current !== move.fromGroup) return;
  return {
    valueType: 'ENTITY',
    refs: move.toGroup
      ? [{ entity_id: move.toGroup, entity_type: 'USER' }]
      : null,
  };
}

/** Replace only the dragged assignee occurrence; keep all other references intact. */
export function projectGroupMoveValue(
  properties: readonly Property[],
  grouping: ProjectListGroupBy,
  move: GanttGroupMove
): PropertyApiValues | undefined {
  if (grouping === 'none' || move.fromGroup === move.toGroup) return;
  const property = properties.find(
    (value) => value.propertyDefinitionId === projectGroupPropertyId(grouping)
  );
  if (grouping === 'agent') return agentMoveValue(property, move);
  if (grouping !== 'assignee') {
    const current =
      property?.valueType === 'SELECT_STRING'
        ? (property.value?.[0] ?? '')
        : '';
    if (current !== move.fromGroup) return;
    return {
      valueType: 'SELECT_STRING',
      values: move.toGroup ? [move.toGroup] : null,
    };
  }
  const refs = property?.valueType === 'ENTITY' ? (property.value ?? []) : [];
  const users = refs.filter((ref) => ref.entity_type === 'USER');
  if (
    move.fromGroup
      ? !users.some((ref) => ref.entity_id === move.fromGroup)
      : users.length > 0
  )
    return;
  if (!move.toGroup) {
    // Unassigned cannot retain another assignment or discard unrelated references.
    if (
      refs.some(
        (ref) => ref.entity_type !== 'USER' || ref.entity_id !== move.fromGroup
      )
    )
      return;
    return { valueType: 'ENTITY', refs: null };
  }
  const next = refs.filter((ref) => ref.entity_id !== move.fromGroup);
  if (!next.some((ref) => ref.entity_id === move.toGroup)) {
    next.push({ entity_id: move.toGroup, entity_type: 'USER' });
  }
  return { valueType: 'ENTITY', refs: next };
}

/** What asking before a project joins another Agent group needs. */
export type AgentGroupMoveConfirmation = {
  projectName: string;
  agentName: (agentId: string) => string;
  /** Reads the project's live task count; undefined when unknown. */
  taskCount: (projectId: string) => Promise<number | undefined>;
  confirm: (confirmation: ProjectAgentConfirmation) => Promise<boolean>;
};

/**
 * Whether a drag between Agent groups may save. Moving a project into an
 * agent's group gives it that agent, so it asks as the project's own Agent
 * pill does, while the project has tasks; moving it to "No agent" or between
 * other groupings never asks.
 */
export async function confirmAgentGroupMove(
  grouping: ProjectListGroupBy,
  move: GanttGroupMove,
  asks: AgentGroupMoveConfirmation
): Promise<boolean> {
  if (grouping !== 'agent' || !move.toGroup) return true;
  const change = {
    entityType: 'INITIATIVE',
    before: move.fromGroup || undefined,
    after: move.toGroup,
  };
  if (!needsProjectAgentConfirm({ ...change, taskCount: undefined }))
    return true;
  const taskCount = await asks.taskCount(move.id);
  if (!needsProjectAgentConfirm({ ...change, taskCount })) return true;
  return asks.confirm({
    agentName: asks.agentName(move.toGroup),
    projectName: asks.projectName,
    taskCount,
  });
}
