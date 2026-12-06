import { useViewControlHotkeys } from '@app/components/view-shell';
import { useWorkspaceDrawerEntry } from '@app/features/agents-view/primitives/drawer-navigation';
import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { createSearchParams } from '@app/lib/split-router';
import {
  SplitHeaderScope,
  useSplitHeaderScope,
} from '@components/app/SplitHeaderScope';
import { useEntryState } from '@components/app/split-layout/entry-state';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { openInNewTab } from '@components/app/tab-layout/open-in-new-tab';
import { useHasPaidAccess } from '@core/auth/license';
import { defaultModelForPlan } from '@core/component/AI/constant';
import { toast } from '@core/component/Toast/Toast';
import {
  enableRoutineBackgroundDrafts,
  enableRoutineStarterTemplates,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { onCleanup, Show, Suspense } from 'solid-js';
import { useRoutinesDiscover } from '../routine-suggestions/routine-suggestions';
import { RoutineDescribe } from './components/routine-describe';
import { RoutineCardsSkeleton } from './components/routines-list';
import { clampDescription, getErrorMessage } from './core/routine-draft';
import {
  featuredTemplates,
  newRoutineDraft,
  type RoutineTemplate,
} from './core/routine-templates';
import { useRoutineCatalog } from './queries/catalog';
import {
  discardDraftJob,
  reportDraftJob,
  startDraftJob,
} from './queries/draft-jobs';
import { createRoutineListSource } from './queries/routine-sources';
import { RoutineAiComposer, useComposerContext } from './routine-ai-composer';
import { RoutineDetail } from './routine-detail';
import { startRoutineDraft } from './routine-draft-start';
import {
  routineContent,
  routineIdFromContent,
  routineListSearch,
} from './routine-navigation';
import { RoutineNew } from './routine-new';
import { useRoutineRowMenuActions } from './routine-row-menu-actions';
import {
  MobileRoutinesCreateAction,
  MobileRoutinesListLeading,
} from './views/mobile/routines-list-header';
import { RoutinesListView } from './views/routines-list';

/** Start a draft here, with progress and review in the existing creator. */
function RoutinesDraftInput(props: {
  defaultModel: string;
  onProgress(): void;
  onReview(): void;
}) {
  const background = useFeatureFlag(enableRoutineBackgroundDrafts);
  const context = useComposerContext({
    defaultModel: () => props.defaultModel,
    decisionsEnabled: () => true,
  });
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const describe = async (description: string) => {
    const job = await startDraftJob(description, context());
    if (typeof job === 'string') return job;
    if (job.state === 'failed' && !disposed) {
      discardDraftJob(job.id);
      return job.message;
    }
    // The shared progress and toast surfaces already see jobs still drafting.
    if (job.state !== 'drafting') await reportDraftJob(job);
    if (!disposed) props.onProgress();
    return undefined;
  };
  return (
    <Show
      when={background().enabled}
      fallback={
        <RoutineAiComposer
          inline
          disabled={background().loading}
          current={() =>
            newRoutineDraft(undefined, {
              defaultModel: props.defaultModel,
              codeSteps: true,
            })
          }
          apply={(draft, description) => {
            startRoutineDraft({
              ...draft,
              description: clampDescription(description),
            });
            props.onReview();
          }}
          defaultModel={props.defaultModel}
          decisionsEnabled
        />
      }
    >
      <RoutineDescribe inline onDescribe={describe} />
    </Show>
  );
}

function RoutinesContent() {
  const userId = useUserId();
  const layout = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  const fromWorkspaceDrawer = useWorkspaceDrawerEntry();
  const selectedId = () => routineIdFromContent(panel.handle.content());
  const open = (id?: string, activate = true) =>
    layout.openWithSplit(routineContent(id), {
      handle: panel.handle,
      activate,
      search: {},
    });
  let focusSearch: (() => void) | undefined;
  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: () => panel.isPanelActive() && !selectedId(),
    search: {
      description: 'Search routines',
      run: () => {
        focusSearch?.();
        return true;
      },
    },
  });
  const source = createRoutineListSource((error) =>
    toast.alert('Could not update routine', { subtext: getErrorMessage(error) })
  );
  const menu = useRoutineRowMenuActions(source, {
    open: (id) => open(id),
    openInNewSplit: (id) =>
      layout.openWithSplit(routineContent(id), {
        preferNewSplit: true,
        activate: true,
        search: {},
      }),
    openInNewTab: (id) => openInNewTab(() => open(id)),
  });
  const starterTemplates = useFeatureFlag(enableRoutineStarterTemplates);
  const hasPaidAccess = useHasPaidAccess();
  const catalog = useRoutineCatalog();
  const discover = useRoutinesDiscover();
  const mobileSearch = useEntryState('routines.search', { default: '' });
  const [listSearch, setListSearch] = createSearchParams(routineListSearch);
  let creator: ReturnType<typeof layout.popoverSplit>;
  /** New routine: describe it, pick a template, or start fresh. */
  function create() {
    if (creator?.isOpen()) return;
    creator = layout.popoverSplit({
      type: 'component',
      id: 'routine-compose',
      params: { onStart: () => open('new') },
    });
  }
  /** Open the editor with its draft filled in from a template. */
  function startFrom(template: RoutineTemplate) {
    startRoutineDraft(
      newRoutineDraft(template, {
        defaultModel: defaultModelForPlan(hasPaidAccess()),
        codeSteps: true,
      })
    );
    open('new');
  }
  return (
    <Show
      when={selectedId()}
      keyed
      fallback={
        <>
          <MobileRoutinesCreateAction onCreate={create} />
          <RoutinesListView
            mobileLeading={
              <MobileRoutinesListLeading
                fromDrawer={fromWorkspaceDrawer()}
                onBack={() =>
                  panel.handle.canGoBack()
                    ? panel.handle.goBack()
                    : openAgentsPage(layout, 'new')
                }
              />
            }
            search={isTouchDevice() ? mobileSearch : undefined}
            source={source}
            userId={userId}
            registerSearchFocus={(focus) => (focusSearch = focus)}
            onCreate={create}
            onOpen={(id) => open(id)}
            composer={
              <RoutinesDraftInput
                defaultModel={defaultModelForPlan(hasPaidAccess())}
                onProgress={() => {
                  if (panel.isPanelActive()) create();
                }}
                onReview={() => open('new', panel.isPanelActive())}
              />
            }
            templates={
              starterTemplates().enabled
                ? featuredTemplates(catalog(), true)
                : []
            }
            onTemplate={startFrom}
            discover={discover()}
            tab={listSearch.tab}
            onTabChange={(tab) => setListSearch({ tab })}
            menu={menu}
          />
        </>
      }
    >
      {(id) => (
        <>
          <RoutinesTopBar />
          <Show
            when={id !== 'new'}
            fallback={
              <RoutineNew
                onCreated={(id) =>
                  layout.openWithSplit(routineContent(id), {
                    handle: panel.handle,
                    activate: true,
                    search: {},
                    mergeHistory: isTouchDevice(),
                  })
                }
                onCancel={() =>
                  isTouchDevice() && panel.handle.canGoBack()
                    ? panel.handle.goBack()
                    : open()
                }
              />
            }
          >
            <RoutineDetail
              scheduleId={id}
              onBack={() =>
                isTouchDevice() && panel.handle.canGoBack()
                  ? panel.handle.goBack()
                  : open()
              }
              onOpen={(id) => open(id)}
            />
          </Show>
        </>
      )}
    </Show>
  );
}

function RoutinesTopBar() {
  const scope = useSplitHeaderScope();
  return (
    <Show when={scope}>
      {/* Each mobile routine header owns the navigation island. */}
      <SplitHeaderScope.TopBar />
    </Show>
  );
}

export function RoutinesPage() {
  return (
    <SplitHeaderScope.Root when={isTouchDevice()}>
      <Suspense
        fallback={
          <div class="touch:px-3 touch:pt-(--mobile-content-inset-top)">
            <RoutineCardsSkeleton />
          </div>
        }
      >
        <RoutinesContent />
      </Suspense>
    </SplitHeaderScope.Root>
  );
}
