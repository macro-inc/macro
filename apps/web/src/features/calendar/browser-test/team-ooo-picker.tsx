import '@fontsource-variable/inter';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import type { SplitRouter } from '@app/lib/split-router';
import { SplitRouterProvider } from '@app/lib/split-router/solid/context';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Popover } from '@kobalte/core/popover';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { TeamOooMemberPopoverContent } from '../../calendar-view/components/TeamOooMemberPicker';
import { MobileCalendarSidebar } from '../../calendar-view/views/mobile/calendar-sidebar';
import { useTeamOooMemberSelection } from '../hooks/use-team-ooo';
import { provideCalendarView } from './stubs/calendar-contexts';
import { sidebarOpen } from './stubs/view-shell';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
const theme = new URLSearchParams(location.search).get('theme');
if (theme) applyTheme(theme === 'dark' ? 'Macro Dark' : 'Macro Light');

// The phone sidebar's other rows navigate; nothing here follows them.
const ROUTER = {
  navigate: async () => ({ status: 'committed' }),
} as unknown as SplitRouter;

// One synced calendar for the phone sidebar's Calendars section: a
// subscription whose sync failed, so its row shows both of its marks.
const CALENDARS = [
  {
    id: 'calendar-work',
    name: 'Work',
    color: '#5c8aee',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-viewer',
    isSubscription: true,
    syncError: 'HTTP 404',
  },
];

/**
 * The Configure teammate picker over the real member choice and its saved
 * preference: the sidebar's popover content on desktop, and on a phone the
 * whole phone sidebar, whose Team section opens its sheet.
 */
function Picker() {
  const choice = useTeamOooMemberSelection();
  provideCalendarView({
    teamOooMembers: choice.members,
    teamOooMemberIds: choice.selectedMemberIds,
    teamOooDefaultMemberIds: choice.defaultMemberIds,
    setTeamOooMembers: choice.setMembers,
    resetTeamOooMembers: choice.resetMembers,
    sources: () => CALENDARS,
  });
  const [open, setOpen] = createSignal(false);
  return (
    <main class="flex flex-col gap-3 bg-page p-4 text-ink">
      <p role="status" aria-label="Shown teammates">
        {[...choice.selectedMemberIds()].join(' ')}
      </p>
      <Show
        when={isTouchDevice()}
        fallback={
          <Popover
            open={open()}
            onOpenChange={setOpen}
            placement="bottom-start"
            modal={false}
          >
            <Popover.Trigger class="self-start">
              Configure team calendars
            </Popover.Trigger>
            <Show when={open()}>
              <TeamOooMemberPopoverContent
                choice={choice}
                onClose={() => setOpen(false)}
              />
            </Show>
          </Popover>
        }
      >
        <Show when={sidebarOpen()}>
          <MobileCalendarSidebar />
        </Show>
      </Show>
    </main>
  );
}

function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <SplitRouterProvider router={ROUTER}>
        <ChannelDirectoryProvider directory={staticChannelDirectory(() => [])}>
          <Picker />
        </ChannelDirectoryProvider>
      </SplitRouterProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
