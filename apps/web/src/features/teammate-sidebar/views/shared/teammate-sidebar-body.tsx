import { AgentVoiceDialog } from '@app/features/settings/components/agent-voice-dialog';
import {
  notRunningLabel,
  teamAgentRunState,
} from '@app/features/settings/core/team-agent-setup';
import { RemoveTeamAgentDialog } from '@app/features/settings/views/remove-team-agent';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { beginInteraction, TraceFlow } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import { enableTeammatePeople } from '@core/constant/featureFlags';
import { isMobile } from '@core/mobile/isMobile';
import { agentInitial } from '@core/user/agent-initial';
import { createBefore } from '@core/util/before';
import { lazyNamed } from '@core/util/lazyNamed';
import { useIsTeamAdmin } from '@queries/team/teams';
import type { TeamAgent } from '@service-auth/team-agents';
import { Tabs } from '@ui';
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
import { AdminsOnly, PaneLoading, PaneMessage } from '../panes/pane-states';
import {
  ChangeTeammateRoleDialog,
  RenameTeammateDialog,
  TeammateActionsMenu,
} from './teammate-edit-dialogs';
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
const PeoplePane = lazyNamed(
  () => import('../panes/people-pane'),
  'PeoplePane'
);

/** The panes shown: People only once its flag has answered on. */
function shownPanes(people: boolean): TeammatePane[] {
  return TEAMMATE_PANES.filter((pane) => pane !== 'people' || people);
}

function paneLabel(pane: TeammatePane): string {
  return match(pane)
    .with('tasks', () => t('teammateSidebar.tasks'))
    .with('computer', () => t('teammateSidebar.computer'))
    .with('mail', () => t('teammateSidebar.mail'))
    .with('access', () => t('teammateSidebar.access'))
    .with('costs', () => t('teammateSidebar.costs'))
    .with('people', () => t('teammatePeople.people'))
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
    .with('setting_up', (state) => ({
      text: notRunningLabel(state),
      tone: 'busy',
    }))
    .with('setup_failed', (state) => ({
      text: notRunningLabel(state),
      tone: 'attention',
    }))
    .with('offline', 'not_running', (state) => ({
      text: notRunningLabel(state),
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

type TeammateMenuAction = {
  kind: 'rename' | 'role' | 'voice' | 'remove';
  agent: TeamAgent;
};

function TeammateMenuDialogs(props: {
  action: TeammateMenuAction | undefined;
  agent: TeamAgent;
  onClose: () => void;
  onCloseAutoFocus: (event: Event) => void;
  onSaveName: (name: string, target?: TeamAgent) => Promise<void>;
  onSaveRole: (role: string, target?: TeamAgent) => Promise<void>;
}) {
  const target = () => props.action?.agent ?? props.agent;

  return (
    <>
      <RenameTeammateDialog
        open={props.action?.kind === 'rename'}
        name={target().name}
        onClose={props.onClose}
        onCloseAutoFocus={props.onCloseAutoFocus}
        onSave={(name) => props.onSaveName(name, props.action?.agent)}
      />
      <ChangeTeammateRoleDialog
        open={props.action?.kind === 'role'}
        name={target().name}
        role={target().jobDescription}
        onClose={props.onClose}
        onCloseAutoFocus={props.onCloseAutoFocus}
        onSave={(role) => props.onSaveRole(role, props.action?.agent)}
      />
      <AgentVoiceDialog
        teamId={target().teamId}
        agent={props.action?.kind === 'voice' ? props.action.agent : undefined}
        onClose={props.onClose}
        onCloseAutoFocus={props.onCloseAutoFocus}
      />
      <RemoveTeamAgentDialog
        agent={props.action?.kind === 'remove' ? props.action.agent : undefined}
        onClose={props.onClose}
        onCloseAutoFocus={props.onCloseAutoFocus}
      />
    </>
  );
}

function AgentTeammateBody(props: { agent: TeamAgent }) {
  const sidebar = useTeammateSidebarOrThrow();
  const editing = createTeammateEdits(() => props.agent);
  const isTeamAdmin = useIsTeamAdmin();
  const canManage = () => isTeamAdmin(props.agent.teamId);
  // Captures the teammate targeted when opening Rename, Change role, Change voice or Remove.
  const [menuAction, setMenuAction] = createSignal<TeammateMenuAction>();
  let menuTrigger: HTMLButtonElement | undefined;
  const activeMenuAction = () => (canManage() ? menuAction() : undefined);
  const restoreMenuFocus = () => {
    if (menuTrigger?.isConnected) menuTrigger.focus();
  };
  const closeMenuDialog = () => {
    setMenuAction(undefined);
    // Dialogs mounted inside <Show> unmount before Kobalte runs close autofocus.
    queueMicrotask(restoreMenuFocus);
  };
  const onDialogCloseAutoFocus = (event: Event) => {
    event.preventDefault();
    restoreMenuFocus();
  };
  const listening = createBefore(
    () => props.agent.activity?.listeningUntil ?? undefined
  );
  const status = () => statusOf(props.agent, listening());
  const peopleFlag = useFeatureFlag(enableTeammatePeople);
  const shown = () => shownPanes(peopleFlag().enabled);
  const options = () =>
    shown().map((id) => ({ value: id, label: paneLabel(id) }));
  // A pane not shown (People, saved where its flag was on) reads as Tasks;
  // a saved People waits while its flag loads rather than flashing Tasks.
  const pane = () => {
    const saved = sidebar.pane();
    if (shown().includes(saved)) return saved;
    return saved === 'people' && peopleFlag().loading ? saved : 'tasks';
  };
  const choosePane = (next: TeammatePane) => {
    if (next !== 'people') {
      sidebar.setPane(next);
      return;
    }
    // One trace from the click until the pane has read the computer.
    const interaction = beginInteraction('teammate.people.open');
    sidebar.setPane(next);
    interaction.end();
  };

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
          canManage() ? (
            <TeammateActionsMenu
              name={props.agent.name}
              cloneBrain={{
                userId: props.agent.userId,
                name: props.agent.name,
              }}
              triggerRef={(element) => {
                menuTrigger = element;
              }}
              onRename={() =>
                setMenuAction({ kind: 'rename', agent: props.agent })
              }
              onChangeRole={() =>
                setMenuAction({ kind: 'role', agent: props.agent })
              }
              onChangeVoice={() =>
                setMenuAction({ kind: 'voice', agent: props.agent })
              }
              onRemove={() =>
                setMenuAction({ kind: 'remove', agent: props.agent })
              }
              onCloseAutoFocus={(event) => {
                if (menuAction()) event.preventDefault();
              }}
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
      <TeammateMenuDialogs
        action={activeMenuAction()}
        agent={props.agent}
        onClose={closeMenuDialog}
        onCloseAutoFocus={onDialogCloseAutoFocus}
        onSaveName={editing.saveName}
        onSaveRole={editing.saveRole}
      />
      <nav
        aria-label={t('teammateSidebar.panes')}
        class="flex shrink-0 justify-start border-b border-edge-muted px-3 pb-3"
      >
        {/* Six panes (People on) no longer fit a 360px sidebar on one line. */}
        <Tabs
          aria-label={t('teammateSidebar.panes')}
          variant="choices"
          size="sm"
          wrap
          options={options()}
          value={pane()}
          onChange={choosePane}
        />
      </nav>
      <section
        aria-label={paneLabel(pane())}
        data-teammate-pane={pane()}
        class="flex min-h-0 flex-1 flex-col"
      >
        <Suspense fallback={<PaneLoading />}>
          <Switch>
            <Match when={pane() === 'tasks'}>
              <TasksPane agent={props.agent} />
            </Match>
            <Match when={pane() === 'computer'}>
              <ComputerPane agent={props.agent} />
            </Match>
            <Match when={pane() === 'mail'}>
              <AdminsOnly teamId={props.agent.teamId}>
                <MailPane agent={props.agent} />
              </AdminsOnly>
            </Match>
            <Match when={pane() === 'access'}>
              <AccessPane agent={props.agent} />
            </Match>
            <Match when={pane() === 'costs'}>
              <AdminsOnly teamId={props.agent.teamId}>
                <CostsPane agent={props.agent} />
              </AdminsOnly>
            </Match>
            <Match when={pane() === 'people'}>
              <Show when={!peopleFlag().loading} fallback={<PaneLoading />}>
                <TraceFlow
                  name="teammate.people"
                  key={() => props.agent.userId}
                >
                  <PeoplePane agent={props.agent} />
                </TraceFlow>
              </Show>
            </Match>
          </Switch>
        </Suspense>
      </section>
    </div>
  );
}
