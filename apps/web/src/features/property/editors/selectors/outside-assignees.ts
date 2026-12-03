import { useUserId } from '@core/context/user';
import type { IUser } from '@core/user';
import { usePinnedContactUsers } from '@queries/contacts/use-directory';
import {
  type OutsideTeamEntity,
  useOutsideTeamPeople,
} from '@queries/share/outside-team-people';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import { isOutsidePerson, outsideTeamTest } from './assignee-options';
import { createRecentOutsideAssignees } from './recent-outside-assignees';

type TeamRoster = {
  users: Accessor<IUser[]>;
  isLoading: Accessor<boolean>;
  isError: Accessor<boolean>;
};

/**
 * The people outside the viewer's team an Assignees picker offers: those who
 * can already open `entity` (a task or project being edited), then those the
 * viewer assigned before. `remember` records the outside people a pick adds.
 */
export function useOutsideAssignees(options: {
  enabled: Accessor<boolean>;
  entity: Accessor<OutsideTeamEntity | undefined>;
  team: TeamRoster;
}) {
  const viewerId = useUserId();
  const withAccess = useOutsideTeamPeople(() =>
    options.enabled() ? options.entity() : undefined
  );
  const recent = createRecentOutsideAssignees(viewerId);
  // Each read once, so the list holds still while the picker is open: who can
  // open the item from the first current answer (an older one shows until its
  // refetch lands), and the recents as it opens. A later refetch, or a pick
  // saved to the recents, waits for the next opening.
  const accessAtOpen = createMemo<string[] | undefined>(
    (held) => held ?? (withAccess.current() ? withAccess.ids() : undefined)
  );
  const remembered = createMemo(() => recent.saved());
  const ids = createMemo(() => [
    ...new Set([
      ...(accessAtOpen() ?? withAccess.ids() ?? []),
      ...remembered(),
    ]),
  ]);
  const named = usePinnedContactUsers(ids, options.enabled);
  const isOutside = createMemo(() =>
    outsideTeamTest(options.team.users(), viewerId())
  );

  return {
    ids,
    named,
    isOutside: (id: string) => isOutside()(id),
    remember: (picked: Iterable<string>) => {
      // A roster still loading would count teammates as outside.
      if (options.team.isLoading() || options.team.isError()) return;
      const team = options.team.users();
      const viewer = viewerId();
      recent.remember(
        [...picked].filter((id) => isOutsidePerson(id, team, viewer))
      );
    },
  };
}

/** The editor's entity, as the outside-team lookup names it. */
export function outsideTeamEntity(
  selfFilter: { entityType: EntityType; blockId?: string } | undefined
): OutsideTeamEntity | undefined {
  const id = selfFilter?.blockId;
  if (!id) return undefined;
  return match(selfFilter.entityType)
    .with('TASK', () => ({ entityType: 'document' as const, id }))
    .with('INITIATIVE', () => ({ entityType: 'initiative' as const, id }))
    .with(
      'CALENDAR_EVENT',
      'CALL_RECORD',
      'CHANNEL',
      'CHAT',
      'COMPANY',
      'CONTACT',
      'DATABASE_ROW',
      'DOCUMENT',
      'PROJECT',
      'THREAD',
      'USER',
      () => undefined
    )
    .exhaustive();
}
