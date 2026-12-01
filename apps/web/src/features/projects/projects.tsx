import { listOwnedSlotName } from '@app/components/list/owned-slots';
import {
  makeCopyEntityIdAction,
  makeCopyLinkAction,
} from '@app/features/next-soup/actions';
import { TasksCreateAction } from '@app/features/tasks-view/tasks-create-action';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { createSearchParams } from '@app/lib/split-router';
import { usePending } from '@app/observability/flow';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  useSplitPanelOrThrow,
  withSplitPanelOwner,
} from '@components/app/split-layout/layoutUtils';
import {
  enableEntityAppearance,
  enableGantt,
  enableTaskStartDate,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { usePropertyUserDisplay } from '@property/hooks/usePropertyUserDisplay';
import { queryClient } from '@queries/client';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { initiativeClient } from '@service-storage/initiative';
import { Button } from '@ui';
import {
  createEffect,
  createSignal,
  ErrorBoundary,
  type JSX,
  on,
  onCleanup,
  type ParentProps,
  Show,
  Suspense,
} from 'solid-js';
import { useChangeEntityIcon } from '../entity-appearance/entity-appearance';
import { useProjectSavedViews } from './context/project-saved-views-context';
import {
  type ProjectsContext,
  ProjectsProvider,
  useProjectsContext,
} from './context/projects-context';
import type { ProjectScope } from './core/project';
import { createProjectReferenceNavigation } from './open-project-reference';
import {
  createProjectCollection,
  type ProjectListActivation,
} from './primitives/project-collection';
import { createProjectCollectionPersistence } from './project-collection-persistence';
import { projectCollectionSearch } from './project-collection-search';
import { ProjectShareLauncher } from './project-share';
import { createProjectReferencesQuery } from './queries/project-references';
import { createProjectSources } from './queries/project-sources';
import { ProjectAssignment } from './views/project-assignment';
import { ProjectsCollection } from './views/projects-collection';

/** The production capabilities, for hosts outside the Projects view. */
export function createProjectsContext(): ProjectsContext {
  const userId = useUserId();
  const startDates = useFeatureFlag(enableTaskStartDate);
  return {
    ...createProjectSources(
      initiativeClient,
      { client: getGraphqlSoupClient, cacheHost: getGraphqlSoupCacheHost },
      queryClient,
      userId
    ),
    startDatesEnabled: () => startDates().enabled,
    createReferencesSource: (id) => {
      const query = createProjectReferencesQuery(getGraphqlSoupClient, id);
      return {
        references: query.references,
        failed: query.failed,
        retry: query.retry,
        open: createProjectReferenceNavigation(),
      };
    },
  };
}

export function Projects(props: ParentProps) {
  return <ProjectsContent>{props.children}</ProjectsContent>;
}

function ProjectsContent(props: ParentProps) {
  const context = createProjectsContext();
  return (
    <ErrorBoundary
      fallback={(_, reset) => (
        <div role="alert" class="p-4">
          Could not load projects.{' '}
          <Button variant="ghost" onClick={reset}>
            Try again
          </Button>
        </div>
      )}
    >
      <Suspense
        fallback={
          <div role="status" class="p-4 text-ink-muted">
            Loading projects…
          </div>
        }
      >
        <ProjectsProvider context={context}>{props.children}</ProjectsProvider>
      </Suspense>
    </ErrorBoundary>
  );
}

type ProjectsTabProps = {
  onOpen: (id: string, event?: MouseEvent, newSplit?: boolean) => void;
  search?: Parameters<typeof createProjectCollection>[0]['search'];
  scope?: () => ProjectScope;
  title?: string;
  mobileNavigation?: JSX.Element;
};

export function ProjectsTab(props: ProjectsTabProps) {
  return (
    <Projects>
      <ProjectsCollectionHost {...props} />
    </Projects>
  );
}

function ProjectsCollectionHost(props: ProjectsTabProps) {
  const panel = useSplitPanelOrThrow();
  const layout = useSplitLayout();
  const context = useProjectsContext();
  const savedViews = useProjectSavedViews();
  const ganttFlag = useFeatureFlag(enableGantt);
  const [search, setSearch] = createSearchParams(projectCollectionSearch);
  const activation = withSplitPanelOwner(
    listOwnedSlotName('initiatives:activation'),
    () => ({
      current: undefined as
        | ((id: string, metadata?: ProjectListActivation) => void)
        | undefined,
    })
  );
  const open = (id: string, metadata?: ProjectListActivation) =>
    props.onOpen(id, metadata?.event, metadata?.newSplit);
  activation.current = open;
  onCleanup(() => {
    if (activation.current === open) activation.current = undefined;
  });
  const persistence = createProjectCollectionPersistence(panel.handle);
  const collection = withSplitPanelOwner(
    listOwnedSlotName('initiatives:collection'),
    () =>
      createProjectCollection({
        ...persistence,
        captureState: (read) =>
          persistence.captureState(() => {
            const snapshot = read();
            if (!savedViews) return snapshot;
            return {
              ...snapshot,
              ...savedViews.persistentSettings(),
              search: savedViews.selectedId() ? '' : snapshot.search,
            };
          }),
        createSource: context.createCollectionSource,
        search: props.search,
        settings: savedViews
          ? { value: savedViews.settings, update: savedViews.updateSettings }
          : undefined,
        scope: () => savedViews?.scope() ?? props.scope?.() ?? 'all',
        enabled: savedViews?.ready,
        userId: context.userId,
        onOpen: (id, metadata) => activation.current?.(id, metadata),
      })
  );
  usePending('projects.collection', () => {
    if (savedViews && !savedViews.ready()) return false;
    return collection.state().kind === 'loading';
  });
  // URL history restores the entry snapshot, not the latest layout selection.
  const entryLayout = collection.layout();
  createEffect(
    on(
      () => [search.layout, savedViews?.selectedId()] as const,
      ([layout, savedViewId], previous) => {
        // A saved definition owns its raw layout, including the phone List fallback.
        if (savedViewId) return;
        const leavingSavedView = previous?.[1] !== undefined;
        const fallback = leavingSavedView ? 'list' : entryLayout;
        collection.setLayout(layout ?? fallback);
      }
    )
  );
  const displayCollection = {
    ...collection,
    setLayout: (layout: 'list' | 'gantt') => {
      const selected = collection.setLayout(layout);
      setSearch({ layout: selected });
      return selected;
    },
  };
  const copyLink = makeCopyLinkAction({ silent: true });
  const copyId = makeCopyEntityIdAction({ silent: true });
  const changeIcon = useChangeEntityIcon();
  const appearanceFlag = useFeatureFlag(enableEntityAppearance);
  const [sharing, setSharing] = createSignal<string>();
  return (
    <>
      <ProjectsCollection
        createAction={
          <Show when={!isTouchDevice()}>
            <TasksCreateAction presentation="toolbar" />
          </Show>
        }
        onOpen={open}
        collection={displayCollection}
        title={props.title}
        mobileNavigation={props.mobileNavigation}
        ganttEnabled={ganttFlag().enabled}
        createAssigneeName={(id) => usePropertyUserDisplay(id).name}
        onCreate={(initialDraft) =>
          layout.popoverSplit({
            type: 'component',
            id: 'project-compose',
            params: initialDraft ? { initialDraft } : undefined,
          })
        }
        scopeId={panel.splitHotkeyScope}
        isActive={panel.isPanelActive}
        canOpenInNewSplit={() =>
          globalSplitManager()?.canAppendSplit() ?? false
        }
        onCopyLink={(id) => copyLink.executeByBlock(id, 'initiative')}
        onCopyId={(id) => copyId.executeById(id)}
        onShare={(projectId) => setSharing(projectId)}
        onChangeIcon={
          appearanceFlag().enabled
            ? (project) =>
                changeIcon({
                  type: 'initiative',
                  id: project.id,
                  name: project.name,
                  ownerId: '',
                  appearance: project.appearance,
                })
            : undefined
        }
      />
      <Show when={sharing()} keyed>
        {(projectId) => (
          <ProjectShareLauncher
            projectId={projectId}
            onClose={() => setSharing(undefined)}
          />
        )}
      </Show>
    </>
  );
}

export function ProjectAssignmentDialog(props: {
  taskIds: readonly string[];
  onClose(): void;
}) {
  return (
    <Projects>
      <ProjectAssignment taskIds={props.taskIds} onClose={props.onClose} />
    </Projects>
  );
}
