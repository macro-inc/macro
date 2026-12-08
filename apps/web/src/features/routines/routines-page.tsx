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
  enableRoutineStarterTemplates,
  routineUsage,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show, Suspense } from 'solid-js';
import { useRoutinesDiscover } from '../routine-suggestions/routine-suggestions';
import { RoutineCardsSkeleton } from './components/routines-list';
import { getErrorMessage } from './core/routine-draft';
import {
  featuredTemplates,
  newRoutineDraft,
  type RoutineTemplate,
} from './core/routine-templates';
import { useRoutineCatalog } from './queries/catalog';
import { createRoutineListSource } from './queries/routine-sources';
import { createRoutinesUsage } from './queries/usage';
import { RoutineDetail } from './routine-detail';
import { startRoutineDraft } from './routine-draft-start';
import {
  routineContent,
  routineIdFromContent,
  routineListSearch,
} from './routine-navigation';
import { RoutineNew } from './routine-new';
import { useRoutineRowMenuActions } from './routine-row-menu-actions';
import { RoutinesDraftInput } from './routines-draft-input';
import {
  MobileRoutinesCreateAction,
  MobileRoutinesListLayout,
  MobileRoutinesListLeading,
} from './views/mobile/routines-list-header';
import { RoutinesListView } from './views/routines-list';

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
  const usageFlag = useFeatureFlag(routineUsage);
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
            mobileLayout={MobileRoutinesListLayout}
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
            createUsage={usageFlag().enabled ? createRoutinesUsage : undefined}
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
