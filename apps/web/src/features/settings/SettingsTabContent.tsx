import type { SettingsTab } from '@core/constant/SettingsState';
import { useSettingsTabAvailable } from '@core/constant/settingsTabsConfig';
import { lazyNamed } from '@core/util/lazyNamed';
import { Show, Suspense } from 'solid-js';
import { CalendarSettings } from '../calendar/calendar-settings';
import { CallSettings } from '../call-settings/call-settings';
import { CrmSettings as Crm } from '../crm/crm-settings';
import { Usage } from '../usage/usage';
import { Account } from './Account';
import { AccountManagers } from './AccountManagers';
import { Admin } from './Admin';
import { Agent } from './Agent';
import { AgentSettings } from './AgentSettings';
import { ApiKeys } from './ApiKeys';
import { Appearance } from './Appearance';
import { Billing } from './Billing';
import { Bots } from './Bots';
import { SettingsPageSkeleton } from './components/settings-skeletons';
import { Downloads } from './Downloads';
import { EmailSettings } from './email-settings';
import { IntegrationsPage } from './IntegrationsPage';
import { NativeApp } from './NativeApp';
import { Notifications } from './Notifications';
import { Shortcuts } from './Shortcuts';
import { Tags } from './Tags';
import { TasksSettings } from './TasksSettings';
import { TeamPage } from './Team';
import { TeamGeneral } from './TeamGeneral';
import { TeamMembers } from './TeamMembers';

const RoutineSettings = lazyNamed(
  () => import('../routines/routine-settings'),
  'RoutineSettings'
);

/**
 * Shared forms for desktop panels and mobile sheet detail pages. `phone` is
 * set by the phone settings sheet, for settings phones leave out.
 */
export function SettingsTabContent(props: {
  tab: SettingsTab;
  phone?: boolean;
  teamId?: string;
}) {
  const isAvailable = useSettingsTabAvailable();
  const isCurrentTab = (tab: SettingsTab) =>
    props.tab === tab && isAvailable(tab);
  return (
    <Suspense fallback={<SettingsPageSkeleton />}>
      <Show when={isCurrentTab('Account')}>
        <Account />
      </Show>
      <Show when={isCurrentTab('Email')}>
        <EmailSettings displayOptions={!props.phone} />
      </Show>
      <Show when={isCurrentTab('Calendar')}>
        <CalendarSettings />
      </Show>
      <Show when={isCurrentTab('Calls')}>
        <CallSettings />
      </Show>
      <Show when={isCurrentTab('Tasks')}>
        <TasksSettings />
      </Show>
      <Show when={isCurrentTab('API Keys')}>
        <ApiKeys />
      </Show>
      <Show when={isCurrentTab('Account Managers')}>
        <AccountManagers />
      </Show>
      <Show when={isCurrentTab('Notifications')}>
        <Notifications />
      </Show>
      <Show when={isCurrentTab('Billing')}>
        <Billing />
      </Show>
      <Show when={isCurrentTab('Usage')}>
        <Usage />
      </Show>
      <Show when={isCurrentTab('Appearance')}>
        <Appearance />
      </Show>
      <Show when={isCurrentTab('Shortcuts')}>
        <Shortcuts />
      </Show>
      <Show when={isCurrentTab('Team')}>
        <TeamPage>{(team) => <TeamGeneral team={team} />}</TeamPage>
      </Show>
      <Show when={isCurrentTab('Team Members')}>
        <TeamPage teamId={props.teamId}>
          {(team) => <TeamMembers team={team} />}
        </TeamPage>
      </Show>
      <Show when={isCurrentTab('Tags')}>
        <Tags />
      </Show>
      <Show when={isCurrentTab('CRM')}>
        <Crm />
      </Show>
      <Show when={isCurrentTab('Connected')}>
        <IntegrationsPage />
      </Show>
      <Show when={isCurrentTab('Downloads')}>
        <Downloads />
      </Show>
      <Show when={isCurrentTab('Native App')}>
        <NativeApp />
      </Show>
      <Show when={isCurrentTab('Agent')}>
        <Agent />
      </Show>
      <Show when={isCurrentTab('Agents')}>
        <AgentSettings />
      </Show>
      <Show when={isCurrentTab('Routines')}>
        <RoutineSettings />
      </Show>
      <Show when={isCurrentTab('Harness')}>
        <AgentSettings initialSection="runtimes" />
      </Show>
      <Show when={isCurrentTab('Bots')}>
        <Bots />
      </Show>
      <Show when={isCurrentTab('Admin')}>
        <Admin />
      </Show>
    </Suspense>
  );
}
