import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useHasPaidAccess } from '@core/auth/license';
import { defaultModelForPlan } from '@core/component/AI/constant';
import { enableEntityAppearance } from '@core/constant/featureFlags';
import { getDisplayName } from '@core/user/displayName';
import { tryMacroId } from '@core/user/macroId';
import { createSignal, onCleanup, Show } from 'solid-js';
import type {
  RoutineCreatorSource,
  RoutineDraftStorage,
} from './context/routine-sources';
import type { ScheduleDraft } from './core/draft';
import {
  clearRoutineComposerDraft,
  loadRoutineComposerDraft,
  draftSlot,
  loadTemplateComposerDraft,
  saveRoutineComposerDraft,
} from './draft-storage';
import { createRoutineCreatorSource } from './queries/routine-sources';
import {
  createRoutineConnectedApps,
  RoutineApps,
  RoutineConnectApp,
} from './routine-apps';
import { RoutineCreatedItem } from './routine-created-item';
import { onRoutineDraftStarted } from './routine-draft-start';
import { RoutineExecutionPicker } from './routine-execution-picker';
import { RoutinePromptEditor } from './routine-prompt-editor';
import { createRoutineStepAuthor } from './routine-step-author';
import { useChangeSubRoutineIcon } from './routine-sub-routine-icon';
import { RoutineTriggers } from './routine-triggers';
import { MobileRoutineEditorHeader } from './views/mobile/routine-editor-header';
import { RoutineNewView } from './views/routine-new';

/**
 * Production composition for a new routine's page, in the routines pane, and
 * for the same page bringing a routine up to a new version of its template.
 */
export function RoutineNew(props: {
  /** A shared template opened as this routine's draft. */
  template?: ScheduleDraft;
  /**
   * A routine's update to a new version of its template, `template` its
   * draft: saving updates that routine through `source`, never creates one.
   */
  update?: { version: number; source: RoutineCreatorSource };
  onCreated(id: string): void;
  onCancel(): void;
}) {
  const source = props.update?.source ?? createRoutineCreatorSource();
  const hasPaidAccess = useHasPaidAccess();
  const appearanceFlag = useFeatureFlag(enableEntityAppearance);
  const changeSubRoutineIcon = useChangeSubRoutineIcon();
  // A template's page starts from what was left there before, else the
  // template, and keeps its draft apart from a new routine's and from each
  // routine's update.
  const templateId = props.template?.template?.id;
  const slot = props.template && draftSlot(props.template);
  // Each start remounts the page, so its editors take the new draft.
  const [start, setStart] = createSignal<{ draft?: ScheduleDraft }>(
    props.template
      ? {
          draft: loadTemplateComposerDraft(props.template),
        }
      : {}
  );
  // Starting a new routine elsewhere replaces only a new routine's page.
  if (!templateId)
    onCleanup(onRoutineDraftStarted((draft) => setStart({ draft })));
  return (
    <Show when={start()} keyed>
      {(current) => {
        // A page a newer start replaced must not write over that draft.
        const live = () => start() === current;
        const storage: RoutineDraftStorage = {
          load: () => current.draft ?? loadRoutineComposerDraft(slot),
          save: (draft) => {
            if (live()) saveRoutineComposerDraft(draft);
          },
          clear: () => {
            if (live()) clearRoutineComposerDraft(slot);
          },
        };
        return (
          <RoutineNewView
            mobileHeader={(header) => <MobileRoutineEditorHeader {...header} />}
            source={source}
            defaultModel={defaultModelForPlan(hasPaidAccess())}
            decisionsEnabled
            CreatedItem={RoutineCreatedItem}
            nameOf={(id) =>
              getDisplayName(tryMacroId(id)) || t('routineTemplates.someone')
            }
            storage={storage}
            updating={Boolean(props.update)}
            slots={{
              PromptEditor: RoutinePromptEditor,
              ExecutionPicker: RoutineExecutionPicker,
              Triggers: RoutineTriggers,
              Apps: RoutineApps,
              ConnectApp: RoutineConnectApp,
              createConnectedApps: createRoutineConnectedApps,
              createStepAuthor: createRoutineStepAuthor,
              get changeSubRoutineIcon() {
                return appearanceFlag().enabled
                  ? changeSubRoutineIcon
                  : undefined;
              },
            }}
            onCreated={props.onCreated}
            onCancel={props.onCancel}
          />
        );
      }}
    </Show>
  );
}
