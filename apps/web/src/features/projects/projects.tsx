import { listOwnedSlotName } from '@app/components/list/owned-slots';
import { useCrmRecordRows } from '@app/features/crm/crm-record-properties';
import { usePipelineRecordDisplay } from '@app/features/crm/pipeline-record-mention';
import {
  makeCopyEntityIdAction,
  makeCopyLinkAction,
  makeFavoriteAction,
} from '@app/features/next-soup/actions';
import { TasksCreateAction } from '@app/features/tasks-view/tasks-create-action';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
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
  enableProjectFolders,
  enableTaskStartDate,
} from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import type { InitiativeEntity } from '@entity';
import { usePropertyUserDisplay } from '@property/hooks/usePropertyUserDisplay';
import { useWholeDayDates, wholeDayZone } from '@property/utils/whole-day';
import { queryClient } from '@queries/client';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { initiativeClient } from '@service-storage/initiative';
import { applyProjectTemplate } from '@service-storage/project-templates';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Accessor,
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
import { projectTemplateApplyInput } from '../project-templates/queries/application';
import { useProjectTemplates } from '../project-templates/queries/templates';
import { useProjectSavedViews } from './context/project-saved-views-context';
import {
  type ProjectsContext,
  ProjectsProvider,
  useProjectsContext,
} from './context/projects-context';
import type { Project, ProjectFilters, ProjectScope } from './core/project';
import { createProjectReferenceNavigation } from './open-project-reference';
import {
  createProjectCollection,
  type ProjectListActivation,
} from './primitives/project-collection';
import { createProjectCollectionPersistence } from './project-collection-persistence';
import { projectCollectionSearch } from './project-collection-search';
import { ProjectShareLauncher } from './project-share';
import { createInitiativeInput } from './queries/create-project';
import { createProjectReferencesQuery } from './queries/project-references';
import { createProjectSources } from './queries/project-sources';
import { ProjectAssignment } from './views/project-assignment';
import { ProjectsCollection } from './views/projects-collection';
import { ProjectsList } from './views/projects-list';

/** The production capabilities, for hosts outside the Projects view. */
export function createProjectsContext(): ProjectsContext {
  const userId = useUserId();
  const startDates = useFeatureFlag(enableTaskStartDate);
  const projectFolders = useFeatureFlag(enableProjectFolders);
  const wholeDays = useWholeDayDates();
  const templates = useProjectTemplates();
  return {
    ...createProjectSources(
      initiativeClient,
      {
        client: getGraphqlSoupClient,
        cacheHost: getGraphqlSoupCacheHost,
        wholeDayZone: () => wholeDayZone(wholeDays()),
      },
      queryClient,
      userId,
      undefined,
      async (input) => {
        if (!templates.enabled() && !input.templateApplication?.request)
          return throwOnErr(() =>
            initiativeClient.create(createInitiativeInput(input))
          );
        const request = projectTemplateApplyInput(
          input,
          Intl.DateTimeFormat().resolvedOptions().timeZone
        );
        if (input.templateApplication)
          input.templateApplication.request ??= structuredClone(request);
        const result = await throwOnErr(() => applyProjectTemplate(request));
        if (result.state !== 'complete')
          throw new Error(
            t('tasksView.starterTasksIncomplete', {
              completed: result.completedTasks,
              count: result.totalTasks,
            })
          );
        return throwOnErr(() => initiativeClient.get(result.projectId));
      }
    ),
    startDatesEnabled: () => startDates().enabled,
    projectFoldersEnabled: () =>
      !projectFolders().loading && projectFolders().enabled,
    templates,
    createReferencesSource: (id) => {
      const query = createProjectReferencesQuery(getGraphqlSoupClient, id);
      return {
        references: query.references,
        failed: query.failed,
        retry: query.retry,
        open: createProjectReferenceNavigation(),
        recordDisplay: (pipelineId, record) =>
          usePipelineRecordDisplay(
            pipelineId,
            () => record().id,
            () => (record().type === 'company' ? 'COMPANY' : 'CONTACT')
          ),
      };
    },
    crmRecordRows: useCrmRecordRows(),
  };
}

/** `fallback` is the host's own skeleton while project data first loads. */
export function Projects(props: ParentProps<{ fallback?: JSX.Element }>) {
  return (
    <ProjectsContent fallback={props.fallback}>
      {props.children}
    </ProjectsContent>
  );
}

function ProjectsContent(props: ParentProps<{ fallback?: JSX.Element }>) {
  const context = createProjectsContext();
  return (
    <ErrorBoundary
      fallback={(_, reset) => (
        <div role="alert" class="p-4">
          {t('tasksView.loadProjectsFailedPeriod')}{' '}
          <Button variant="ghost" onClick={reset}>
            {t('tasksView.tryAgain')}
          </Button>
        </div>
      )}
    >
      <Suspense
        fallback={
          props.fallback ?? (
            <Skeleton.List label={t('tasksView.loadingProjects')} count={3} />
          )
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
  const rowMenus = useProjectRowMenuHost();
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
        canOpenInNewSplit={rowMenus.canOpenInNewSplit}
        onCopyLink={rowMenus.onCopyLink}
        onCopyId={rowMenus.onCopyId}
        onShare={rowMenus.onShare}
        favorite={rowMenus.favorite}
        onChangeIcon={rowMenus.changeIcon()}
      />
      <rowMenus.ShareLauncher />
    </>
  );
}

/** What the menus of every production project list do in the app. */
function useProjectRowMenuHost() {
  const copyLink = makeCopyLinkAction({ silent: true });
  const copyId = makeCopyEntityIdAction({ silent: true });
  const changeIcon = useChangeEntityIcon();
  const appearanceFlag = useFeatureFlag(enableEntityAppearance);
  const favoriteAction = makeFavoriteAction();
  const [sharing, setSharing] = createSignal<string>();
  const projectEntity = (project: Project): InitiativeEntity => ({
    type: 'initiative',
    id: project.id,
    name: project.name,
    ownerId: '',
    appearance: project.appearance,
  });
  return {
    canOpenInNewSplit: () => globalSplitManager()?.canAppendSplit() ?? false,
    onCopyLink: (id: string) => copyLink.executeByBlock(id, 'initiative'),
    onCopyId: (id: string) => copyId.executeById(id),
    onShare: (projectId: string) => setSharing(projectId),
    favorite: {
      isFavorited: (project: Project) =>
        favoriteAction.isFavorited(projectEntity(project)),
      toggle: (projects: readonly Project[]) =>
        fireAndForget(
          favoriteAction.execute(projects.map(projectEntity)),
          'projects'
        ),
    },
    changeIcon: () =>
      appearanceFlag().enabled
        ? (project: Project) => changeIcon(projectEntity(project))
        : undefined,
    ShareLauncher: () => (
      <Show when={sharing()} keyed>
        {(projectId) => (
          <ProjectShareLauncher
            projectId={projectId}
            onClose={() => setSharing(undefined)}
          />
        )}
      </Show>
    ),
  };
}

type CrmRecordProjectsListProps = {
  crmRecord: NonNullable<ProjectFilters['crmRecord']>;
  search: { value: Accessor<string>; onChange: (value: string) => void };
  onOpen: (id: string, metadata?: ProjectListActivation) => void;
  /** The focusable list, for a host search field that hands focus back. */
  ref?: (element: HTMLDivElement) => void;
  loadingContent: JSX.Element;
  errorContent: (retry: () => Promise<void>) => JSX.Element;
  emptyContent: JSX.Element;
  /**
   * Called once each time the list starts failing, kept rows or not, so the
   * record can be read again: its projects fail once it is archived.
   */
  onFailure?: () => void;
};

/**
 * The Projects view's rows, menus and keyboard model, limited to the projects
 * linked to a CRM company or contact, under the host's own header and states.
 */
export function CrmRecordProjectsList(props: CrmRecordProjectsListProps) {
  return (
    <Projects>
      <CrmRecordProjectsListHost {...props} />
    </Projects>
  );
}

function CrmRecordProjectsListHost(props: CrmRecordProjectsListProps) {
  const panel = useSplitPanelOrThrow();
  const context = useProjectsContext();
  const commands = context.createCommands();
  const definitions = context.createPropertyDefinitionsSource();
  const collection = createProjectCollection({
    createSource: (filters, enabled) =>
      context.createCollectionSource(
        () => ({ ...filters?.(), crmRecord: props.crmRecord }),
        enabled
      ),
    userId: context.userId,
    search: props.search,
    onOpen: (id, metadata) => props.onOpen(id, metadata),
  });
  usePending(
    'projects.collection',
    () => collection.state().kind === 'loading'
  );
  createEffect(
    on(
      () => {
        const state = collection.state();
        return (
          state.kind === 'error' ||
          (state.kind === 'ready' && !!state.backgroundError)
        );
      },
      (failed, wasFailed) => {
        if (failed && !wasFailed) props.onFailure?.();
      },
      { defer: true }
    )
  );
  const rowMenus = useProjectRowMenuHost();
  return (
    <>
      <ProjectsList
        collection={collection}
        commands={commands}
        definitions={definitions.properties}
        scopeId={panel.splitHotkeyScope}
        isActive={panel.isPanelActive}
        canOpenInNewSplit={rowMenus.canOpenInNewSplit}
        onOpen={props.onOpen}
        onCopyLink={rowMenus.onCopyLink}
        onCopyId={rowMenus.onCopyId}
        onShare={rowMenus.onShare}
        favorite={rowMenus.favorite}
        onChangeIcon={rowMenus.changeIcon()}
        ref={props.ref}
        loadingContent={props.loadingContent}
        errorContent={props.errorContent(collection.refresh)}
        emptyContent={props.emptyContent}
      />
      <rowMenus.ShareLauncher />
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
