import { ManagedByIndicator } from '@app/features/account-manager/managed-by-indicator';
import {
  useCalendarTeamSharingFlag,
  useCalendarTimeZoneSettingFlag,
} from '@app/features/calendar/hooks/use-calendar-ui-flag';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useLogout } from '@core/auth/logout';
import { UserIcon } from '@core/component/UserIcon';
import {
  enableAgentNotifications,
  enableConversationDefaults,
  enableCustomTaskStatuses,
  enableWhatsappLinked,
} from '@core/constant/featureFlags';
import { useSettingsTabs } from '@core/constant/settingsTabsConfig';
import { useEmail, useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { useOutlookAvailable } from '@queries/auth/outlook-link';
import { isRealNamePart, useOwnUserName } from '@queries/auth/user-name-self';
import { useMacroComputersRollout } from '@queries/computers/computers';
import { Show, Suspense } from 'solid-js';
import { useMobileSettings } from './context/mobile-settings';
import { MobileSettingsSheet } from './MobileSettingsSheet';
import { SettingsTabContent } from './SettingsTabContent';
import { useTeamSettingsGroups } from './teamSettingsGroups';

export function MobileSettings() {
  const settings = useMobileSettings();
  const macroComputers = useMacroComputersRollout();
  const agentNotifications = useFeatureFlag(enableAgentNotifications);
  const whatsappLinked = useFeatureFlag(enableWhatsappLinked);
  const conversationDefaults = useFeatureFlag(enableConversationDefaults);
  const customTaskStatuses = useFeatureFlag(enableCustomTaskStatuses);
  const calendarTimeZone = useCalendarTimeZoneSettingFlag();
  const calendarTeamSharing = useCalendarTeamSharingFlag();
  // Always mounted on phones; read the providers only once settings open.
  const outlook = useOutlookAvailable(settings.open);
  const { groups, searchGroups } = useSettingsTabs();
  const navGroups = useTeamSettingsGroups(groups);
  const userId = useUserId();
  const email = useEmail();
  const name = useOwnUserName();
  const logout = useLogout();
  const displayName = () => {
    const value = name();
    return (
      [value?.first_name, value?.last_name].filter(isRealNamePart).join(' ') ||
      email()?.split('@')[0] ||
      t('settingsNav.yourAccount')
    );
  };

  return (
    <MobileSettingsSheet
      open={settings.open()}
      page={settings.page()}
      groups={navGroups()}
      searchGroups={searchGroups()}
      emailRowStyle={false}
      outlook={outlook()}
      macroComputers={macroComputers().enabled}
      agentNotifications={agentNotifications().enabled}
      whatsappLinked={whatsappLinked().enabled}
      calendarTimeZone={calendarTimeZone()}
      calendarTeamSharing={calendarTeamSharing()}
      conversationDefaults={conversationDefaults().enabled}
      customTaskStatuses={customTaskStatuses().enabled}
      name={displayName()}
      email={email() ?? ''}
      avatar={
        <Suspense fallback={<span>{displayName().slice(0, 1)}</span>}>
          <Show
            when={userId()}
            keyed
            fallback={<span>{displayName().slice(0, 1)}</span>}
          >
            {(id) => (
              <UserIcon id={id} size="fill" suppressClick showTooltip={false} />
            )}
          </Show>
        </Suspense>
      }
      accountNotice={<ManagedByIndicator />}
      onClose={settings.close}
      onNavigate={settings.selectPage}
      onLogout={() => {
        fireAndForget(logout(), 'logout');
      }}
      renderPage={(page) => (
        <SettingsTabContent tab={page} teamId={settings.teamId()} phone />
      )}
    />
  );
}
