import { useViewControlHotkeys } from '@app/components/view-shell';
import { useConnectCalendar } from '@app/features/calendar/hooks/use-connect-calendar';
import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import { createSearchParams, useBeforeLeave } from '@app/lib/split-router';
import {
  useSplitDisplayName,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserContext } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getDisplayName, macroIdToEmail, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { useNavigate } from '@solidjs/router';
import { Skeleton } from '@ui';
import { type ParentProps, Suspense } from 'solid-js';
import { copyBookingLink, schedulingLink } from './booking-link';
import { bookingLinksSearch } from './booking-links-search';
import { SchedulingProvider } from './context/scheduling-context';
import { bookingLinkAgentSeed } from './core/booking-agent';
import type { SchedulingScope } from './core/types';
import { useBookingAccounts } from './queries/booking-accounts';
import {
  createSchedulingSource,
  useManageBookingMutation,
  usePersonalBookingProfile,
} from './queries/source';
import { BookingWorkspaceView } from './views/booking-workspace-view';

export function SchedulingHost(props: ParentProps) {
  const navigate = useNavigate();
  const manageBooking = useManageBookingMutation();
  const user = useUserContext();
  const team = useCurrentTeamQuery();
  const settings = useSettingsState();
  const bookingAccounts = useBookingAccounts();
  const personal = usePersonalBookingProfile(() => user.userId() ?? '');
  const connectCalendar = useConnectCalendar();
  const currentTeam = () => (team.isSuccess ? team.data : undefined);
  const members = () => {
    const result = (currentTeam()?.members ?? []).map((member) => {
      const id = tryMacroId(member.user_id);
      return {
        id: member.user_id,
        name: id ? getDisplayName(id) : member.user_id,
        email: id ? macroIdToEmail(id) : member.user_id,
      };
    });
    const userId = user.userId();
    if (userId && !result.some((member) => member.id === userId)) {
      const id = tryMacroId(userId);
      result.push({
        id: userId,
        name: id ? getDisplayName(id) : userId,
        email: id ? macroIdToEmail(id) : userId,
      });
    }
    return result;
  };
  const scopes = (): SchedulingScope[] => {
    const result: SchedulingScope[] = [
      {
        id: user.userId() ?? 'me',
        name: 'Personal',
        canEdit: true,
        canManageBookings: true,
      },
    ];
    const data = currentTeam();
    if (data) {
      const role = data.members.find((m) => m.user_id === user.userId())?.role;
      result.push({
        id: data.team.id,
        name: data.team.name,
        teamId: data.team.id,
        canEdit: role !== undefined,
        canManageBookings: role === 'admin' || role === 'owner',
      });
    }
    return result;
  };
  return (
    <SchedulingProvider
      value={{
        manageBooking: async (id) => {
          const receipt = await manageBooking.mutateAsync(id);
          settings.closeSettings();
          navigate(`/booking/${id}#${receipt.token}`);
        },
        scopes,
        members,
        bookingAccounts,
        canTakeBookings: personal.canTakeBookings,
        connectCalendar: () => fireAndForget(connectCalendar(), 'scheduling'),
        userId: () => user.userId() ?? '',
        createBookingLinkWithAgent: async (scope) => {
          const seed = bookingLinkAgentSeed(scope);
          await openChatWithInput(seed.input, {
            instructions: seed.instructions,
          });
        },
        createSource: createSchedulingSource,
        link: schedulingLink,
        openTeamSettings: () => settings.openSettings('Team'),
        copyLink: async (profile, slug, options) => {
          if (!(await copyBookingLink(profile, slug, options)))
            throw new Error('Could not copy booking link');
        },
      }}
    >
      {props.children}
    </SchedulingProvider>
  );
}

export function BookingLinksWorkspace() {
  const panel = useSplitPanelOrThrow();
  let focusSearch: (() => boolean) | undefined;
  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: () => panel.isPanelActive() && !isTouchDevice(),
    search: {
      description: 'Search scheduling',
      run: () => focusSearch?.() ?? false,
    },
  });
  const [search, setSearch] = createSearchParams(bookingLinksSearch);
  useSplitDisplayName(() => 'Scheduling');
  let beforeLeave:
    | ((signal: AbortSignal) => boolean | Promise<boolean>)
    | undefined;
  let unsaved: (() => boolean) | undefined;
  useBeforeLeave(({ signal }) => beforeLeave?.(signal) ?? true, {
    search: [bookingLinksSearch.namespace],
    protectsWork: () => unsaved?.() ?? false,
  });
  return (
    <SplitPanel.Root>
      <SplitPanel.Body>
        <Suspense fallback={<Skeleton.Pane label="Loading booking links" />}>
          <SchedulingHost>
            <BookingWorkspaceView
              registerSearchFocus={(focus) => (focusSearch = focus)}
              search={search}
              onSearchChange={(patch) => setSearch(patch)}
              registerBeforeLeave={(guard, hasChanges) => {
                beforeLeave = guard;
                unsaved = hasChanges;
                return () => {
                  if (beforeLeave === guard) {
                    beforeLeave = undefined;
                    unsaved = undefined;
                  }
                };
              }}
            />
          </SchedulingHost>
        </Suspense>
      </SplitPanel.Body>
    </SplitPanel.Root>
  );
}
