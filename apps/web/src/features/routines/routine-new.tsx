import { useHasPaidAccess } from '@core/auth/license';
import { defaultModelForPlan } from '@core/component/AI/constant';
import { getDisplayName } from '@core/user/displayName';
import { tryMacroId } from '@core/user/macroId';
import { createSignal, onCleanup, Show } from 'solid-js';
import type { RoutineDraftStorage } from './context/routine-sources';
import type { ScheduleDraft } from './core/draft';
import {
  clearRoutineComposerDraft,
  loadRoutineComposerDraft,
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
import { RoutineTriggers } from './routine-triggers';
import { MobileRoutineEditorHeader } from './views/mobile/routine-editor-header';
import { RoutineNewView } from './views/routine-new';

/**
 * The draft a page opened from a template starts from: the one left from
 * reviewing that template before, else the template's own.
 */
function templateStart(template: ScheduleDraft) {
  const saved = loadRoutineComposerDraft();
  return saved && saved.template?.id === template.template?.id
    ? saved
    : template;
}

/** Production composition for a new routine's page, in the routines pane. */
export function RoutineNew(props: {
  /** A shared template opened as this routine's draft. */
  template?: ScheduleDraft;
  onCreated(id: string): void;
  onCancel(): void;
}) {
  const source = createRoutineCreatorSource();
  const hasPaidAccess = useHasPaidAccess();
  // Each start remounts the page, so its editors take the new draft.
  const [start, setStart] = createSignal<{ draft?: ScheduleDraft }>(
    props.template ? { draft: templateStart(props.template) } : {}
  );
  onCleanup(onRoutineDraftStarted((draft) => setStart({ draft })));
  return (
    <Show when={start()} keyed>
      {(current) => {
        // A page a newer start replaced must not write over that draft.
        const live = () => start() === current;
        const storage: RoutineDraftStorage = {
          load: () => current.draft ?? loadRoutineComposerDraft(),
          save: (draft) => {
            if (live()) saveRoutineComposerDraft(draft);
          },
          clear: () => {
            if (live()) clearRoutineComposerDraft();
          },
        };
        return (
          <RoutineNewView
            mobileHeader={(header) => <MobileRoutineEditorHeader {...header} />}
            source={source}
            defaultModel={defaultModelForPlan(hasPaidAccess())}
            decisionsEnabled
            CreatedItem={RoutineCreatedItem}
            nameOf={(id) => getDisplayName(tryMacroId(id)) || 'Someone'}
            storage={storage}
            slots={{
              PromptEditor: RoutinePromptEditor,
              ExecutionPicker: RoutineExecutionPicker,
              Triggers: RoutineTriggers,
              Apps: RoutineApps,
              ConnectApp: RoutineConnectApp,
              createConnectedApps: createRoutineConnectedApps,
              createStepAuthor: createRoutineStepAuthor,
            }}
            onCreated={props.onCreated}
            onCancel={props.onCancel}
          />
        );
      }}
    </Show>
  );
}
