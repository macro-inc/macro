import '../../../src/index.css';
import { NotificationSoundSection } from '@app/features/notification-sounds/components/NotificationSoundSection';
import { DEFAULT_NOTIFICATION_SOUND_SETTINGS } from '@app/features/notification-sounds/core/settings';
import {
  SettingsPage,
  SettingsSheetContext,
} from '@app/features/settings/primitives';
import { TeamGeneral } from '@app/features/settings/TeamGeneral';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { teamKeys } from '@queries/team/keys';
import type { Team } from '@service-auth/generated/schemas/team';
import type { TeamWithMembers } from '@service-auth/generated/schemas/teamWithMembers';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Match, Switch } from 'solid-js';
import { render } from 'solid-js/web';

// `?page=general` shows Team › General, `?page=sounds` the Notifications
// page's Sounds section. `?width=<px>` sizes the page like a split pane;
// without it the page fills the window, as a phone's Settings sheet does.
const search = new URLSearchParams(location.search);
const page = search.get('page') ?? 'general';
const paneWidth = search.get('width');

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
document.documentElement.dataset.themeLight = 'true';
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const OWNER = 'macro|owner@example.com';
const team: Team = {
  id: 'team-1',
  name: 'Northwind',
  slug: 'northwind',
  owner_id: OWNER,
  allow_non_admin_invites: true,
  crm_enabled: false,
  enterprise: false,
  prevent_completing_blocked_tasks: false,
};
// The owner sees every General row; the seeded reads stay fresh, so the page
// makes no requests.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: OWNER,
  email: 'owner@example.com',
  authenticated: true,
});
queryClient.setQueryData(teamKeys.detail(team.id).queryKey, {
  team,
  members: [
    { user_id: OWNER, role: 'owner', team_id: team.id, plan: 'premium' },
  ],
  crm_member_access: {},
} satisfies TeamWithMembers);

const SOUNDS_ON = { ...DEFAULT_NOTIFICATION_SOUND_SETTINGS, enabled: true };

function Fixture() {
  return (
    <div
      class="bg-panel text-ink"
      classList={{ 'h-dvh': !!paneWidth, 'h-screen w-screen': !paneWidth }}
      style={paneWidth ? { width: `${paneWidth}px` } : undefined}
    >
      {/* On a phone, Settings pages show in the Settings sheet. */}
      <SettingsSheetContext.Provider value={isTouchDevice()}>
        <Switch>
          <Match when={page === 'general'}>
            <TeamGeneral team={team} />
          </Match>
          <Match when={page === 'sounds'}>
            <SettingsPage title="Notifications">
              <NotificationSoundSection
                settings={SOUNDS_ON}
                onEnabledChange={() => {}}
                onCallSoundsEnabledChange={() => {}}
                onVolumeChange={() => {}}
                onCategoryChange={() => {}}
                onPreview={() => {}}
              />
            </SettingsPage>
          </Match>
        </Switch>
      </SettingsSheetContext.Provider>
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <Fixture />
        </UserContextProvider>
      </QueryClientProvider>
    ),
    root
  );
