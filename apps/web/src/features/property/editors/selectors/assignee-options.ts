import { isBotPrincipalId } from '@core/constant/macroAgent';
import type { IUser } from '@core/user';
import { peopleBeforeAgents } from '@core/user/people-before-agents';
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
 * The picked people outside the viewer's team whom no list names, with the
 * names the picker showed: someone found by their whole address keeps that
 * name, checked under "Outside your team", once the search clears.
 */
export function pickedOutsiders(
  picked: readonly { id: string; name: string }[],
  rosters: Pick<AssigneeRosters, 'team' | 'named' | 'viewerId'>
): IUser[] {
  return picked
    .filter(
      ({ id }) =>
        isOutsidePerson(id, rosters.team, rosters.viewerId) &&
        !rosters.named.some((user) => user.id === id)
    )
    .map(({ id, name }) => ({ ...userFromId(id), name }));
}

/** Whether two lists name the same people, in the same order. */
export function sameNames(
  left: readonly IUser[],
  right: readonly IUser[]
): boolean {
  return (
    left.length === right.length &&
    left.every(
      (user, index) =>
        user.id === right[index]?.id && user.name === right[index]?.name
    )
  );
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
