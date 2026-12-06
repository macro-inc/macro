import { isBotPrincipalId } from '@core/constant/macroAgent';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { Bot } from '@service-storage/generated/schemas/bot';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';
import { getEntityValues, isEntityProperty } from '../utils/typeGuards';

/**
 * An agent (`bot|<uuid>`) assigned to a task or project works on it by
 * itself. Hosted teammates (`macro|`) and everyone else count as people.
 */
export function isAgentAssigneeId(id: string): boolean {
  return isBotPrincipalId(id);
}

/** The items whose Assignees hold one agent the menu and pills show apart. */
export type AgentAssigneeHost = 'TASK' | 'INITIATIVE';

export function agentAssigneeHost(
  entityType: string | undefined
): AgentAssigneeHost | undefined {
  if (entityType === 'TASK' || entityType === 'INITIATIVE') return entityType;
  return undefined;
}

/** Whether a property is the Assignees property agents are assigned in. */
export function isAssigneesProperty(property: Property): boolean {
  return (
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES &&
    isEntityProperty(property) &&
    property.specificEntityType === 'USER'
  );
}

/** The people and the agents of an Assignees value, each in their order. */
export function splitAssignees<T extends { entity_id: string }>(
  refs: readonly T[]
): { people: T[]; agents: T[] } {
  const people: T[] = [];
  const agents: T[] = [];
  for (const ref of refs) {
    (isAgentAssigneeId(ref.entity_id) ? agents : people).push(ref);
  }
  return { people, agents };
}

/** Assignee ids with the people and only the first agent among them. */
export function withAtMostOneAgent(ids: readonly string[]): string[] {
  const agent = ids.find(isAgentAssigneeId);
  return ids.filter((id) => !isAgentAssigneeId(id) || id === agent);
}

/**
 * The agent an Assignees value shows apart: its last, if any. A value saved
 * before the one-agent rule can list several; the server passes the last one
 * on to tasks joining a project, so the pill names that one.
 */
export function assignedAgentId(property: Property): string | undefined {
  return splitAssignees(getEntityValues(property)).agents.at(-1)?.entity_id;
}

/** The same property holding only its people, for the people pill. */
export function withPeopleOnly(property: Property): Property {
  if (!isEntityProperty(property) || !property.value) return property;
  const { people } = splitAssignees(property.value);
  if (people.length === property.value.length) return property;
  return { ...property, value: people.length > 0 ? people : null };
}

/**
 * The selection after a pick in the Assignees menu. Picking an agent keeps
 * the people and replaces whatever agents were there, so the value holds one
 * agent; picking the current agent (already unchecked by the picker) leaves
 * none. Other picks pass through, so a legacy value with several agents stays
 * as it is until an agent is picked.
 */
export function withOneAgentPicked(
  before: ReadonlySet<string>,
  after: ReadonlySet<string>
): Set<string> {
  const added = [...after].filter(
    (id) => !before.has(id) && isAgentAssigneeId(id)
  );
  const picked = added.at(-1);
  if (!picked) return new Set(after);
  return new Set(
    [...after].filter((id) => id === picked || !isAgentAssigneeId(id))
  );
}

/** The agent a write adds to an Assignees value, if it adds one. */
export function addedAgentId(
  before: readonly EntityReference[],
  after: readonly EntityReference[]
): string | undefined {
  const had = new Set(before.map((ref) => ref.entity_id));
  return after.find(
    (ref) => isAgentAssigneeId(ref.entity_id) && !had.has(ref.entity_id)
  )?.entity_id;
}

/** What an agent's row in the menu says beside its name. */
export type AgentRowHint =
  | { kind: 'works' }
  | { kind: 'replaces'; names: readonly string[] };

/**
 * The selected agent "works automatically"; any other agent "replaces" the
 * selected ones, since picking it unassigns them. Nothing while none is.
 */
export function agentRowHint(
  agentId: string,
  selectedIds: ReadonlySet<string>,
  nameOf: (id: string) => string
): AgentRowHint | undefined {
  if (selectedIds.has(agentId)) return { kind: 'works' };
  const current = [...selectedIds].filter(isAgentAssigneeId);
  if (current.length === 0) return undefined;
  return { kind: 'replaces', names: current.map(nameOf) };
}

/**
 * Whether saving a project's Assignees needs the person's confirmation: it
 * gives the project a new agent while live tasks are already in it, which
 * that agent won't take on. A project with no tasks needs none.
 */
export function needsProjectAgentConfirmation(change: {
  host: AgentAssigneeHost | undefined;
  before: readonly EntityReference[];
  after: readonly EntityReference[];
  liveTaskCount: number | undefined;
}): boolean {
  if (change.host !== 'INITIATIVE') return false;
  if (!addedAgentId(change.before, change.after)) return false;
  // An unknown count still asks: the agent's reach is the point.
  return change.liveTaskCount === undefined || change.liveTaskCount > 0;
}

/** What asking about a project's new agent needs from outside. */
export type ProjectAgentQuestion = {
  /** How many live tasks the project has now; undefined when unknown. */
  liveTaskCount: () => Promise<number | undefined>;
  /** Asks the person, naming the agent and the tasks already there. */
  confirm: (agentId: string, taskCount: number | undefined) => Promise<boolean>;
};

/**
 * Whether a write to a project's Assignees may go ahead: one that gives the
 * project a new agent while live tasks are in it asks first; anything else
 * goes ahead without asking.
 */
export async function projectAgentWriteAllowed(
  change: {
    before: readonly EntityReference[];
    after: readonly EntityReference[];
  },
  question: ProjectAgentQuestion
): Promise<boolean> {
  const agentId = addedAgentId(change.before, change.after);
  if (!agentId) return true;
  const taskCount = await question.liveTaskCount();
  const asks = needsProjectAgentConfirmation({
    host: 'INITIATIVE',
    ...change,
    liveTaskCount: taskCount,
  });
  return asks ? question.confirm(agentId, taskCount) : true;
}

/** The parts of an agent's record that decide who may assign it. */
export type AgentRecord = Pick<
  Bot,
  'has_agent' | 'deleted_at' | 'kind' | 'owner'
>;

/** Who is assigning: their user id and the teams they are in. */
export type AgentViewer = {
  userId: string | undefined;
  teamIds: ReadonlySet<string>;
};

/**
 * Whether someone may assign an agent, by the rule the server enforces on
 * every Assignees write (`crates/bots` `assignee_agents.rs`, the task trigger's
 * own gate): a live agent (it runs sessions, not deleted) that is a system
 * agent, or one they own or one their team owns. Classic Macro runs no
 * sessions and is never one. A menu may offer fewer, never more.
 */
export function canAssignAgent(
  agent: AgentRecord,
  viewer: AgentViewer
): boolean {
  if (!agent.has_agent || agent.deleted_at) return false;
  if (!viewer.userId) return false;
  if (agent.kind === 'system') return true;
  const owner = agent.owner;
  if (!owner) return false;
  if ('user_id' in owner) return owner.user_id === viewer.userId;
  return viewer.teamIds.has(owner.team_id);
}

/**
 * The agents a roster may offer for assigning: those the viewer's own and
 * team agents (`ownIds`, already checked with `canAssignAgent`) and the
 * built-in session agents (`isBuiltIn`), which are system agents. Anything
 * else a roster carries, such as another person's private agent, is dropped.
 */
export function keepAssignable<T extends { id: string }>(
  roster: readonly T[],
  ownIds: ReadonlySet<string>,
  isBuiltIn: (id: string) => boolean,
  viewer: AgentViewer
): T[] {
  const builtIn = canAssignAgent(
    { has_agent: true, deleted_at: null, kind: 'system', owner: null },
    viewer
  );
  return roster.filter(
    (agent) => ownIds.has(agent.id) || (builtIn && isBuiltIn(agent.id))
  );
}
