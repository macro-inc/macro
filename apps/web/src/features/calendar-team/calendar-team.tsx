import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useCalendarTeamIdentityQuery,
  useSetTeamCalendarSharingMutation,
  useTeamCalendarSharingQuery,
} from '@queries/calendar/team';
import type { CalendarTeamIdentity } from '@queries/calendar/team-keys';
import { Skeleton } from '@ui';
import { type Accessor, Show, Suspense } from 'solid-js';
import { useCalendarTeamSharingFlag } from '../calendar/hooks/use-calendar-ui-flag';
import { TeamSharingSettings } from './components/team-sharing-settings';
import type { CalendarSharing } from './core/model';

function useCalendarTeamIdentity(enabled: Accessor<boolean>) {
  const userId = useUserId();
  const query = useCalendarTeamIdentityQuery(userId, enabled);
  const identity = (): CalendarTeamIdentity | undefined => {
    if (!enabled() || !query.isSuccess || query.isPaused) return undefined;
    const team = query.data;
    const user = userId();
    if (!user || !team?.members.some((member) => member.user_id === user))
      return undefined;
    return { userId: user, teamId: team.team.id };
  };
  return { identity, query };
}

/** Shared settings transport; page and desktop presentations use the same identity guard. */
export function useCalendarTeamSettings() {
  const enabled = useCalendarTeamSharingFlag();
  const { identity, query: identityQuery } = useCalendarTeamIdentity(enabled);
  const sharing = useTeamCalendarSharingQuery(identity);
  const setSharing = useSetTeamCalendarSharingMutation();
  return {
    enabled,
    get hasTeam() {
      return identity() !== undefined;
    },
    get teamLoading() {
      return identityQuery.isPending;
    },
    get sharing() {
      return sharing.isSuccess && !sharing.isPaused
        ? sharing.data.sharing
        : undefined;
    },
    get error() {
      return (
        sharing.isError ||
        identityQuery.isError ||
        sharing.isPaused ||
        identityQuery.isPaused
      );
    },
    onChange(value: CalendarSharing) {
      const current = identity();
      if (!current) return;
      setSharing.mutate(
        { identity: current, sharing: value },
        {
          onError: () => toast.failure(t('calendar.sharingSaveFailed')),
        }
      );
    },
    onRetry() {
      fireAndForget(identityQuery.refetch(), 'calendar-team');
      fireAndForget(sharing.refetch(), 'calendar-team');
    },
  };
}

function CalendarTeamSettingsContent() {
  const settings = useCalendarTeamSettings();
  return <TeamSharingSettings {...settings} />;
}

export function CalendarTeamSettings() {
  const enabled = useCalendarTeamSharingFlag();
  return (
    <Show when={enabled()}>
      <Suspense
        fallback={
          <Skeleton.Root
            label={t('calendar.loadingTeamSharing')}
            class="flex flex-col gap-2 px-6"
          >
            <Skeleton.Box radius="lg" class="h-14 w-full" />
            <Skeleton.Box radius="lg" class="h-14 w-full" />
          </Skeleton.Root>
        }
      >
        <CalendarTeamSettingsContent />
      </Suspense>
    </Show>
  );
}
