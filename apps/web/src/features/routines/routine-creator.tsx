import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { useHasPaidAccess } from '@core/auth/license';
import { defaultModelForPlan } from '@core/component/AI/constant';
import {
  enableRoutineBackgroundDrafts,
  enableRoutineStarterTemplates,
} from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { type JSX, Show } from 'solid-js';
import { useRoutineSuggestionsEnabled } from '../routine-suggestions/queries/routine-suggestions';
import type { ScheduleDraft } from './core/draft';
import { clampDescription } from './core/routine-draft';
import { availableTemplates, newRoutineDraft } from './core/routine-templates';
import { useRoutineCatalog } from './queries/catalog';
import { RoutineAiComposer } from './routine-ai-composer';
import { RoutineBackgroundDrafts } from './routine-background-drafts';
import { startRoutineDraft } from './routine-draft-start';
import { routineContent, routineListSearch } from './routine-navigation';
import { MobileRoutineCreatorView } from './views/mobile/routine-creator';
import { RoutineCreatorView } from './views/routine-creator';

/**
 * Production composition for New routine in the shared creation popover. A
 * choice closes it and opens the new routine's page with that draft.
 */
export function RoutineCreator(
  props: {
    /** Opens the new routine's page; by default in the Agents workspace. */
    onStart?: () => void;
  } = {}
) {
  const panel = useSplitPanelOrThrow();
  const layout = useSplitLayout();
  const hasPaidAccess = useHasPaidAccess();
  const defaultModel = () => defaultModelForPlan(hasPaidAccess());
  const background = useFeatureFlag(enableRoutineBackgroundDrafts);
  const starterTemplates = useFeatureFlag(enableRoutineStarterTemplates);
  const catalog = useRoutineCatalog();
  const suggestionsEnabled = useRoutineSuggestionsEnabled();
  // The page reads its first draft from the unsent-draft store.
  const open = () => {
    panel.handle.close();
    if (props.onStart) props.onStart();
    else openAgentsPage(layout, 'routines', { routineId: 'new' });
  };
  const start = (draft: ScheduleDraft) => {
    startRoutineDraft(draft);
    open();
  };
  const context = () => ({ defaultModel: defaultModel(), codeSteps: true });
  const blank = () => newRoutineDraft(undefined, context());
  const startFresh = () => start(blank());
  const apply = (draft: ScheduleDraft, description: string) => {
    const asked = clampDescription(description);
    start(asked ? { ...draft, description: asked } : draft);
  };

  // Discover is where the whole template library is.
  const browseDiscover = () => {
    panel.handle.close();
    layout.openWithSplit(routineContent(), {
      activate: true,
      search: { [routineListSearch.namespace]: { tab: ['discover'] } },
    });
  };

  const view = (slots: CreatorSlots) => (
    <Show
      when={isTouchDevice()}
      fallback={
        <RoutineCreatorView
          templates={
            starterTemplates().enabled
              ? availableTemplates(catalog(), true)
              : []
          }
          describe={slots.describe()}
          drafting={slots.drafting}
          onBrowseDiscover={suggestionsEnabled() ? browseDiscover : undefined}
          onStartFresh={startFresh}
          onTemplate={(template) => start(newRoutineDraft(template, context()))}
          onClose={() => panel.handle.close()}
        />
      }
    >
      <MobileRoutineCreatorView
        describe={slots.describe()}
        drafting={slots.drafting}
      />
    </Show>
  );

  return (
    <Show
      when={background().enabled}
      fallback={view({
        describe: () => (
          <RoutineAiComposer
            apply={apply}
            current={blank}
            defaultModel={defaultModel()}
            decisionsEnabled
          />
        ),
      })}
    >
      <RoutineBackgroundDrafts
        defaultModel={defaultModel()}
        decisionsEnabled
        open={open}
      >
        {view}
      </RoutineBackgroundDrafts>
    </Show>
  );
}

type CreatorSlots = {
  describe(): JSX.Element;
  drafting?: JSX.Element;
};
