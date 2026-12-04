import { teamAgentRunState } from '@app/features/settings/core/team-agent-setup';
import {
  RemoveTeamAgentDialog,
  RemoveTeamAgentMenuItem,
} from '@app/features/settings/views/remove-team-agent';
import { t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import { isMobile } from '@core/mobile/isMobile';
import { agentInitial } from '@core/user/agent-initial';
import { createBefore } from '@core/util/before';
import { lazyNamed } from '@core/util/lazyNamed';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import type { TeamAgent } from '@service-auth/team-agents';
import { Dropdown, Tabs } from '@ui';
import { createSignal, Match, Show, Suspense, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  TeammateIdentity,
  type TeammateTone,
} from '../../components/teammate-identity';
import {
  type TeammateDraft,
  type TeammateSubject,
  useTeammateSidebarOrThrow,
} from '../../context/teammate-sidebar';
import { TEAMMATE_PANES, type TeammatePane } from '../../core/panes';
import { createTeammateEdits } from '../../primitives/teammate-edits';
import { PaneLoading, PaneMessage } from '../panes/pane-states';
import { TeammateFaceDialog } from './teammate-face-dialog';

// The frame and head render with the conversation; each pane's code loads
// behind its own loading state, so the conversation's bundle stays small.
const TasksPane = lazyNamed(() => import('../panes/tasks-pane'), 'TasksPane');
const ComputerPane = lazyNamed(
  () => import('../panes/computer-pane'),
  'ComputerPane'
);
const MailPane = lazyNamed(() => import('../panes/mail-pane'), 'MailPane');
const AccessPane = lazyNamed(
  () => import('../panes/access-pane'),
  'AccessPane'
);
const CostsPane = lazyNamed(() => import('../panes/costs-pane'), 'CostsPane');

function paneLabel(pane: TeammatePane): string {
  return match(pane)
    .with('tasks', () => t('teammateSidebar.tasks'))
    .with('computer', () => t('teammateSidebar.computer'))
    .with('mail', () => t('teammateSidebar.mail'))
    .with('access', () => t('teammateSidebar.access'))
    .with('costs', () => t('teammateSidebar.costs'))
    .exhaustive();
}

function statusOf(
  agent: TeamAgent,
  listening: boolean
): { text: string; tone: TeammateTone } {
  return match(teamAgentRunState(agent))
    .returnType<{ text: string; tone: TeammateTone }>()
    .with('running', () => ({
      text: listening
        ? t('teammateSidebar.statusListening')
        : t('teammateSidebar.statusOnline'),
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

/** The name the sidebar is labelled with. */
export function subjectName(subject: TeammateSubject): string {
  return match(subject)
    .with({ kind: 'agent' }, ({ agent }) => agent.name)
    .with({ kind: 'draft' }, ({ draft }) => draft.name)
    .exhaustive();
}

/**
 * Everything inside the sidebar, the same on desktop and in the phone sheet:
 * the teammate's face and status, then one pane at a time. A teammate still
 * being invited has its face and role, and no panes yet.
 */
export function TeammateSidebarBody(props: { subject: TeammateSubject }) {
  return (
    <Show
      when={props.subject.kind === 'agent' ? props.subject.agent : undefined}
      fallback={
        <Show
          when={
            props.subject.kind === 'draft' ? props.subject.draft : undefined
          }
        >
          {(draft) => <DraftTeammateBody draft={draft()} />}
        </Show>
      }
    >
      {(agent) => <AgentTeammateBody agent={agent()} />}
    </Show>
  );
}

function DraftTeammateBody(props: { draft: TeammateDraft }) {
  return (
    <div
      data-teammate-sidebar-body="draft"
      class="flex min-h-0 min-w-0 flex-1 flex-col"
    >
      <TeammateIdentity
        compact={isMobile()}
        name={props.draft.name}
        role={props.draft.role}
        status={t('teammateSidebar.statusNotAdded')}
        tone="idle"
        face={props.draft.face}
      />
      <PaneMessage
        title={t('teammateSidebar.draftTitle')}
        description={t('teammateSidebar.draftDescription')}
      />
    </div>
  );
}

/** The teammate's ⋯ in the head, for the team's owners and admins. */
function TeammateMenu(props: { name: string; onRemove: () => void }) {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        aria-label={t('teammateSidebar.actionsFor', { name: props.name })}
        tooltip={t('teammateSidebar.actionsFor', { name: props.name })}
      >
        <DotsThreeIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-44">
        <RemoveTeamAgentMenuItem onSelect={props.onRemove} />
      </Dropdown.Content>
    </Dropdown>
  );
}

function AgentTeammateBody(props: { agent: TeamAgent }) {
  const sidebar = useTeammateSidebarOrThrow();
  const editing = createTeammateEdits(() => props.agent);
  const isTeamAdmin = useIsTeamAdmin();
  // Removing it ends the sidebar (the teammate is no longer the team's);
  // the conversation stays, read only.
  const [removing, setRemoving] = createSignal(false);
  const listening = createBefore(
    () => props.agent.activity?.listeningUntil ?? undefined
  );
  const status = () => statusOf(props.agent, listening());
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
        edits={editing.edits()}
        menu={
          isTeamAdmin(props.agent.teamId) ? (
            <TeammateMenu
              name={props.agent.name}
              onRemove={() => setRemoving(true)}
            />
          ) : undefined
        }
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
      <TeammateFaceDialog
        open={editing.faceOpen()}
        pictureUrl={editing.pictureUrl()}
        portrait={editing.portrait()}
        initial={agentInitial(props.agent.name)}
        onClose={editing.closeFace}
        onSave={editing.saveFace}
      />
      <RemoveTeamAgentDialog
        agent={removing() ? props.agent : undefined}
        onClose={() => setRemoving(false)}
      />
      <nav
        aria-label={t('teammateSidebar.panes')}
        class="flex shrink-0 justify-start border-b border-edge-muted px-3 pb-3"
      >
        <Tabs
          aria-label={t('teammateSidebar.panes')}
          variant="choices"
          size="sm"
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
