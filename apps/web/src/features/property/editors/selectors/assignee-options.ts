import { isBotPrincipalId } from '@core/constant/macroAgent';
import type { IUser } from '@core/user';
import { peopleBeforeAgents } from '@core/user/people-before-agents';
import { deepEqual } from '@core/util/compareUtils';
import { scopedUserOptions, userFromId } from './scoped-user-options';

/** What an Assignees picker lists, before any search. */
export type AssigneeRosters = {
  team: readonly IUser[];
  agents: readonly IUser[];
  /**
   * People outside the team to offer, in order: those who can open the item,
   * then those the viewer assigned before.
   */
  outsideIds: readonly string[];
  /** Names for people the rosters don't carry. */
  named: readonly IUser[];
  /** Selected users kept listed while the picker is open. */
  retainedIds: readonly string[];
  viewerId: string | undefined;
};

/**
 * The Assignees options: the viewer, the team, people outside the team, then
 * agents, each once. Outside people never broaden the list beyond those who
 * can open the item and those the viewer assigned before.
 */
export function assigneeOptions(rosters: AssigneeRosters): IUser[] {
  const teamIds = new Set(rosters.team.map((user) => user.id));
  const outside = [...new Set(rosters.outsideIds)]
    .filter(
      (id) =>
        id !== rosters.viewerId && !teamIds.has(id) && !isBotPrincipalId(id)
    )
    .map(
      (id) => rosters.named.find((user) => user.id === id) ?? userFromId(id)
    );
  return peopleBeforeAgents(
    scopedUserOptions(
      [...rosters.team, ...outside, ...rosters.agents],
      [...rosters.named],
      rosters.retainedIds,
      rosters.viewerId
    ),
    (user) => user.id
  );
}

/** Whether a picked id is a person outside the viewer's team. */
export function isOutsidePerson(
  id: string,
  team: readonly IUser[],
  viewerId: string | undefined
): boolean {
  return (
    id !== viewerId &&
    !isBotPrincipalId(id) &&
    !team.some((member) => member.id === id)
  );
}

/**
 * The picked people outside the viewer's team, with the names the picker
 * showed: someone found by their whole address stays listed, checked under
 * "Outside your team", once the search clears, also where nothing else keeps
 * the picker's selection listed.
 */
export function pickedOutsiders(
  picked: readonly { id: string; name: string }[],
  rosters: Pick<AssigneeRosters, 'team' | 'viewerId'>
): IUser[] {
  return picked
    .filter(({ id }) => isOutsidePerson(id, rosters.team, rosters.viewerId))
    .map(({ id, name }) => ({ ...userFromId(id), name }));
}

/**
 * Whether two option lists list the same people with the same details, so a
 * picker can keep its rows, and the elements they hold, when nothing changed.
 */
export function sameOptions(
  left: readonly IUser[] | undefined,
  right: readonly IUser[] | undefined
): boolean {
  if (left === right) return true;
  if (!left || !right || left.length !== right.length) return false;
  return left.every((user, index) => deepEqual(user, right[index]));
}

/**
 * Which listed rows the picker heads "Outside your team": people not on the
 * viewer's team, once a team is known. Without a team there is nothing to be
 * outside of.
 */
export function outsideTeamTest(
  team: readonly IUser[],
  viewerId: string | undefined
): (id: string) => boolean {
  if (team.length === 0) return () => false;
  const teamIds = new Set(team.map((member) => member.id));
  return (id) => id !== viewerId && !isBotPrincipalId(id) && !teamIds.has(id);
}

/** The rows that start an Assignees list's sections, or -1 for none. */
export type AssigneeSections = { outside: number; agents: number };

/**
 * Where an Assignees list browsed without a search starts its sections,
 * skipping the first `pinned` rows (selections pinned above the rest): a
 * heading above the first person outside the team, and a line above the
 * first agent after them. A list without outside people has no sections.
 */
export function assigneeSections(
  ids: readonly string[],
  pinned: number,
  isOutside: (id: string) => boolean
): AssigneeSections {
  const outside = ids.findIndex(
    (id, index) => index >= pinned && isOutside(id)
  );
  if (outside === -1) return { outside: -1, agents: -1 };
  const agents = ids.findIndex(
    (id, index) => index > outside && isBotPrincipalId(id)
  );
  return { outside, agents };
}

/** The rows that start the People-and-Agents menu's sections, or -1 for none. */
export type AgentMenuSections = AssigneeSections & { people: number };

/**
 * Where the People-and-Agents menu, browsed without a search, starts its
 * sections: People above the first person, then, past the first `pinned`
 * rows (people already assigned), a heading above the first person outside
 * the team and Agents above the first agent, whatever else is listed.
 */
export function agentMenuSections(
  ids: readonly string[],
  pinned: number,
  isOutside: ((id: string) => boolean) | undefined
): AgentMenuSections {
  const first = (test: (id: string) => boolean, from = pinned) =>
    ids.findIndex((id, index) => index >= from && test(id));
  const people = first((id) => !isBotPrincipalId(id), 0);
  const outside = isOutside
    ? first((id) => !isBotPrincipalId(id) && isOutside(id))
    : -1;
  const agents = first(isBotPrincipalId);
  return { people: people === outside ? -1 : people, outside, agents };
}
