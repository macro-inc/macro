import { firstPartyBotMark } from '@core/component/firstPartyBotMark';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property, PropertyApiValues } from '../types';
import { getEntityValues } from '../utils/typeGuards';

/**
 * Agents (in-app `bot|` principals) live in a task's or project's single Agent
 * field, and people in its Assignees. One menu edits both.
 */

/** Whether a property is one the People-and-Agents menu edits. */
export function isPeopleOrAgentProperty(propertyDefinitionId: string): boolean {
  return (
    propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES ||
    propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT
  );
}

/**
 * Whether an agent surface draws a principal as the bare robot glyph: an
 * agent with no picture and no brand mark (Macro's and Cursor's keep theirs).
 * People, and agents with a picture, keep their avatar.
 */
export function drawsAgentGlyph(
  id: string,
  photoUrl: string | undefined
): boolean {
  return isBotPrincipalId(id) && !photoUrl && !firstPartyBotMark(id);
}

/** The agent an Agent property holds, if any. */
export function agentIdOf(property: Property | undefined): string | undefined {
  if (!property) return undefined;
  return getEntityValues(property).find((ref) =>
    isBotPrincipalId(ref.entity_id)
  )?.entity_id;
}

/** The people an Assignees value holds; agents never belong there. */
export function peopleRefs(
  refs: readonly EntityReference[]
): EntityReference[] {
  return refs.filter((ref) => !isBotPrincipalId(ref.entity_id));
}

/** The Agent value for `agentId`, or the cleared value. */
export function agentValue(agentId: string | undefined): PropertyApiValues {
  return {
    valueType: 'ENTITY',
    refs: agentId ? [{ entity_id: agentId, entity_type: 'USER' }] : null,
  };
}

/** The Assignees value for the picked people. */
export function peopleValue(
  refs: readonly EntityReference[]
): PropertyApiValues {
  const people = peopleRefs(refs);
  return { valueType: 'ENTITY', refs: people.length > 0 ? people : null };
}

/**
 * The agent after a pick: picking the current agent clears the field, and
 * picking another replaces it, since a task or project has one agent.
 */
export function nextAgent(
  current: string | undefined,
  picked: string
): string | undefined {
  return current === picked ? undefined : picked;
}

/** What an agent row in the menu says beside its name. */
export type AgentRowDetail =
  | { kind: 'works' }
  | { kind: 'replaces'; name: string };

export function agentRowDetail(
  agentId: string,
  selected: { id: string; name: string } | undefined
): AgentRowDetail {
  if (selected && selected.id !== agentId) {
    return { kind: 'replaces', name: selected.name };
  }
  return { kind: 'works' };
}

/**
 * Whether setting a project's agent asks first. A project agent works on every
 * task created in or moved into the project, so adding or replacing one asks,
 * unless the project has no tasks yet. An unknown task count asks too.
 * Clearing the agent, and any change on a task, never asks.
 */
export function needsProjectAgentConfirm(change: {
  entityType: string;
  before: string | undefined;
  after: string | undefined;
  taskCount: number | undefined;
}): boolean {
  if (change.entityType !== 'INITIATIVE') return false;
  if (!change.after || change.after === change.before) return false;
  return change.taskCount === undefined || change.taskCount > 0;
}
