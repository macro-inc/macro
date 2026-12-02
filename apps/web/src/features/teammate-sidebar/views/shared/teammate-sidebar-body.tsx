import { teamAgentRunState } from '@app/features/settings/core/team-agent-setup';
import { t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import { isMobile } from '@core/mobile/isMobile';
import type { TeamAgent } from '@service-auth/team-agents';
import { Tabs } from '@ui';
import { Match, Suspense, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  TeammateIdentity,
  type TeammateTone,
} from '../../components/teammate-identity';
import { useTeammateSidebarOrThrow } from '../../context/teammate-sidebar';
import { TEAMMATE_PANES, type TeammatePane } from '../../core/panes';
import { AccessPane } from '../panes/access-pane';
import { ActivityPane } from '../panes/activity-pane';
import { ComputerPane } from '../panes/computer-pane';
import { CostsPane } from '../panes/costs-pane';
import { MailPane } from '../panes/mail-pane';
import { PaneLoading } from '../panes/pane-states';
import { TasksPane } from '../panes/tasks-pane';

function paneLabel(pane: TeammatePane): string {
  return match(pane)
    .with('tasks', () => t('teammateSidebar.tasks'))
    .with('activity', () => t('teammateSidebar.activity'))
    .with('computer', () => t('teammateSidebar.computer'))
    .with('mail', () => t('teammateSidebar.mail'))
    .with('access', () => t('teammateSidebar.access'))
    .with('costs', () => t('teammateSidebar.costs'))
    .exhaustive();
}

function statusOf(agent: TeamAgent): { text: string; tone: TeammateTone } {
  return match(teamAgentRunState(agent))
    .returnType<{ text: string; tone: TeammateTone }>()
    .with('running', () => ({
      text: t('teammateSidebar.statusOnline'),
      tone: 'live',
    }))
    .with('setting_up', () => ({
      text: t('teamAgents.statusProvisioning'),
      tone: 'busy',
    }))
    .with('setup_failed', () => ({
      text: t('teamAgents.statusSetupFailed'),
      tone: 'attention',
    }))
    .with('offline', () => ({
      text: t('teamAgents.statusOffline'),
      tone: 'idle',
    }))
    .with('not_running', () => ({
      text: t('teamAgents.statusNotRunning'),
      tone: 'idle',
    }))
    .exhaustive();
}

/**
 * Everything inside the sidebar, the same on desktop and in the phone sheet:
 * the teammate's face and status, then one pane at a time.
 */
export function TeammateSidebarBody(props: { agent: TeamAgent }) {
  const sidebar = useTeammateSidebarOrThrow();
  const status = () => statusOf(props.agent);
  const options = () =>
    TEAMMATE_PANES.map((pane) => ({ value: pane, label: paneLabel(pane) }));

  return (
    <div
      data-teammate-sidebar-body
      class="flex min-h-0 min-w-0 flex-1 flex-col"
    >
      <TeammateIdentity
        compact={isMobile()}
        name={props.agent.name}
        role={props.agent.jobDescription}
        status={status().text}
        tone={status().tone}
        face={
          <UserIcon
            id={props.agent.userId}
            name={props.agent.name}
            size="fill"
            suppressClick
            showTooltip={false}
          />
        }
      />
      <nav
        aria-label={t('teammateSidebar.panes')}
        class="flex shrink-0 justify-center border-b border-edge-muted px-3 pb-3"
      >
        <Tabs
          aria-label={t('teammateSidebar.panes')}
          variant="choices"
          size="sm"
          wrap
          options={options()}
          value={sidebar.pane()}
          onChange={sidebar.setPane}
        />
      </nav>
      <section
        aria-label={paneLabel(sidebar.pane())}
        data-teammate-pane={sidebar.pane()}
        class="flex min-h-0 flex-1 flex-col"
      >
        <Suspense fallback={<PaneLoading />}>
          <Switch>
            <Match when={sidebar.pane() === 'tasks'}>
              <TasksPane agent={props.agent} />
            </Match>
            <Match when={sidebar.pane() === 'activity'}>
              <ActivityPane agent={props.agent} />
            </Match>
            <Match when={sidebar.pane() === 'computer'}>
              <ComputerPane agent={props.agent} />
            </Match>
            <Match when={sidebar.pane() === 'mail'}>
              <MailPane agent={props.agent} />
            </Match>
            <Match when={sidebar.pane() === 'access'}>
              <AccessPane agent={props.agent} />
            </Match>
            <Match when={sidebar.pane() === 'costs'}>
              <CostsPane agent={props.agent} />
            </Match>
          </Switch>
        </Suspense>
      </section>
    </div>
  );
}
