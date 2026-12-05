import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { EntityAppearanceMenu } from '@app/features/entity-appearance/appearance-menu';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useHasPaidAccess } from '@core/auth/license';
import { useBlockId } from '@core/block';
import { defaultModelForPlan } from '@core/component/AI/constant';
import { chatAttachmentMentionToMarkdown } from '@core/component/AI/util/chatAttachmentMention';
import { toast } from '@core/component/Toast/Toast';
import {
  enableEntityAppearance,
  enableRoutineSharing,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSystemSkillsQuery } from '@queries/storage/system-skills';
import type { RoutineTemplateUpdate } from '@service-scheduled-action/generated/schemas';
import {
  createSignal,
  getOwner,
  type JSX,
  Match,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import { EntityAppearanceTrigger } from '../entity-appearance/entity-appearance';
import { TemplateUpdateNotice } from './components/template-update-notice';
import { getErrorMessage } from './core/routine-draft';
import {
  createAgentHistoryMetadata,
  createChatHistoryMetadata,
} from './queries/history-metadata';
import { createRoutineDetailSource } from './queries/routine-sources';
import { runRefusalMessage } from './queries/run-refusal';
import {
  createRoutineConnectedApps,
  RoutineApps,
  RoutineConnectApp,
} from './routine-apps';
import { RoutineExecutionPicker } from './routine-execution-picker';
import { RoutinePromptEditor } from './routine-prompt-editor';
import { createRoutineStepAuthor } from './routine-step-author';
import { useChangeSubRoutineIcon } from './routine-sub-routine-icon';
import {
  openShareRoutineDialog,
  RoutineFromTemplate,
} from './routine-template';
import { RoutineTemplateUpdateReview } from './routine-template-update';
import { RoutineTriggers } from './routine-triggers';
import { createTemplateUpdateOffer } from './template-update-offer';
import { MobileRoutineEditorHeader } from './views/mobile/routine-editor-header';
import { RoutineDetailView } from './views/routine-detail';

/** The built-in skill for composing routines (crates/system_skills). */
const COMPOSE_ROUTINES_SKILL = 'Compose Routines';

export function Routine() {
  const scheduleId = useBlockId();
  const layout = useSplitLayout();
  onMount(() => {
    if (scheduleId === 'new') {
      openAgentsPage(layout, 'routines', { routineId: 'new' });
    }
  });
  return (
    <Show when={scheduleId !== 'new'}>
      <RoutineDetail scheduleId={scheduleId} />
    </Show>
  );
}

export function RoutineDetail(props: {
  scheduleId: string;
  initialTab?: 'settings' | 'history';
  onBack?: () => void;
  onOpen?: (id: string) => void;
}) {
  const layout = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  const userId = useUserId();
  const hasPaidAccess = useHasPaidAccess();
  const sharing = useFeatureFlag(enableRoutineSharing);
  const appearanceFlag = useFeatureFlag(enableEntityAppearance);
  const changeSubRoutineIcon = useChangeSubRoutineIcon();
  const back = () => {
    if (props.onBack) props.onBack();
    else if (isTouchDevice() && panel.handle.canGoBack()) panel.handle.goBack();
    else openAgentsPage(layout, 'routines');
  };
  const open = (id: string) =>
    props.onOpen
      ? props.onOpen(id)
      : openAgentsPage(layout, 'routines', { routineId: id });
  const source = createRoutineDetailSource(() => props.scheduleId, userId, {
    onError: (title, error) =>
      toast.alert(title, {
        subtext: runRefusalMessage(error) ?? getErrorMessage(error),
      }),
    onDuplicated: (id) => {
      toast.success('Duplicated');
      open(id);
    },
  });
  const remove = () => {
    const entity = source.entity();
    if (!entity || entity.ownerId !== userId()) return;
    // Its sub-routines are deleted with it: say how many.
    const created = source.subRoutines().length;
    openBulkEditModal({
      view: 'delete',
      entities: [entity],
      note:
        created > 0
          ? t('subRoutines.deleteNote', { count: created })
          : undefined,
      onFinish: back,
      onError: () => toast.failure('Failed to delete'),
    });
  };
  const owner = getOwner();
  const share = () => {
    const routine = source.routine();
    if (!routine) return;
    openShareRoutineDialog(
      {
        routineId: routine.id,
        name: routine.name,
      },
      owner
    );
  };
  const systemSkills = useSystemSkillsQuery();
  /**
   * Ask AI, as on other surfaces: a new conversation with this routine and
   * the Compose Routines skill attached, waiting for what to change.
   */
  const compose = () => {
    const routine = source.routine();
    if (!routine) return;
    // System skills carry no slug to the client; their names are fixed.
    const skill = systemSkills
      .skills()
      .find((skill) => skill.name === COMPOSE_ROUTINES_SKILL);
    const mentions = [
      skill &&
        chatAttachmentMentionToMarkdown({
          documentId: skill.id,
          documentName: skill.name,
          blockName: 'skill',
        }),
      chatAttachmentMentionToMarkdown({
        documentId: routine.id,
        documentName: routine.name,
        blockName: 'routine',
      }),
    ].filter(Boolean);
    fireAndForget(openChatWithInput(`${mentions.join(' ')} `), 'routines');
  };
  // Routines run as their owner, so everyone else gets the shared template
  // as a new routine of their own to review and create.
  // The server reads a routine only to its owner, so for anyone else the
  // routine never loads and its refused read is what says so. Until then
  // (loading, or a failure that could be passing) the owner's view shows.
  const ownedByViewer = () => {
    const routine = source.routine();
    if (routine) return routine.ownerId === userId();
    return !source.readRefused();
  };
  // A newer version of the routine's template, offered to its owner, and
  // the review it opens in place of the page.
  const templateUpdate = createTemplateUpdateOffer(
    () => props.scheduleId,
    source.routine,
    userId
  );
  const [reviewing, setReviewing] = createSignal<RoutineTemplateUpdate>();
  /** The routine's icon as the owner's Change icon button. */
  const changeIcon = (icon: JSX.Element) => (
    <Show when={source.entity()}>
      {(entity) => (
        <EntityAppearanceTrigger entity={entity()} editable>
          {icon}
        </EntityAppearanceTrigger>
      )}
    </Show>
  );
  return (
    <Switch>
      <Match when={!ownedByViewer()}>
        <RoutineFromTemplate
          scheduleId={props.scheduleId}
          onCreated={open}
          onCancel={back}
        />
      </Match>
      <Match when={reviewing()} keyed>
        {(update) => (
          <RoutineTemplateUpdateReview
            scheduleId={props.scheduleId}
            update={update}
            onDone={() => setReviewing(undefined)}
            onCancel={() => setReviewing(undefined)}
          />
        )}
      </Match>
      <Match when={ownedByViewer()}>
        <RoutineDetailView
          templateUpdate={
            <Show when={templateUpdate.update()}>
              {(update) => (
                <TemplateUpdateNotice
                  templateName={update().template.name}
                  onReview={() => setReviewing(update())}
                  onIgnore={() => templateUpdate.ignore(update())}
                />
              )}
            </Show>
          }
          mobileHeader={(header) => <MobileRoutineEditorHeader {...header} />}
          source={source}
          userId={userId}
          identityIcon={
            appearanceFlag().enabled && ownedByViewer() && source.entity()
              ? changeIcon
              : undefined
          }
          appearanceMenu={
            <Show
              when={
                appearanceFlag().enabled && ownedByViewer() && source.entity()
              }
            >
              {(entity) => <EntityAppearanceMenu entity={entity()} />}
            </Show>
          }
          defaultModel={defaultModelForPlan(hasPaidAccess())}
          decisionsEnabled
          initialTab={props.initialTab}
          onBack={back}
          onDelete={remove}
          onRename={(name) => {
            if (!props.onBack) panel.handle.setDisplayName(name);
          }}
          onOpenRun={(resource, newSplit) =>
            layout.openWithSplit(resource, {
              activate: true,
              preferNewSplit: newSplit,
            })
          }
          onOpenItem={(item, newSplit) =>
            layout.openWithSplit(
              { type: item.block, id: item.id },
              { activate: true, preferNewSplit: newSplit }
            )
          }
          onCopyPrompt={async (prompt) => {
            const copied = await writeClipboardData({ 'text/plain': prompt });
            if (!copied) toast.alert('Could not copy prompt');
            return copied;
          }}
          onShare={sharing().enabled ? share : undefined}
          onCompose={compose}
          onOpenTemplate={sharing().enabled ? open : undefined}
          onOpenRoutine={open}
          slots={{
            PromptEditor: RoutinePromptEditor,
            ExecutionPicker: RoutineExecutionPicker,
            Triggers: RoutineTriggers,
            Apps: RoutineApps,
            ConnectApp: RoutineConnectApp,
            createConnectedApps: createRoutineConnectedApps,
            createStepAuthor: createRoutineStepAuthor,
            get changeSubRoutineIcon() {
              return appearanceFlag().enabled && ownedByViewer()
                ? changeSubRoutineIcon
                : undefined;
            },
            createChatMetadata: createChatHistoryMetadata,
            createAgentMetadata: createAgentHistoryMetadata,
          }}
        />
      </Match>
    </Switch>
  );
}
