import { useProjectsContext } from '@app/features/projects/context/projects-context';
import {
  canEditProject,
  type ProjectSection,
  shownProjectSection,
} from '@app/features/projects/core/project';
import { useOpenProjectTask } from '@app/features/projects/open-project-task';
import { ProjectBreadcrumb } from '@app/features/projects/project-breadcrumb';
import { ProjectDetail } from '@app/features/projects/project-detail';
import { openProjectTaskComposer } from '@app/features/projects/project-task-composer';
import {
  ProjectTasksProvider,
  type ProjectTasksProviderProps,
} from '@app/features/projects/project-tasks-provider';
import { Projects } from '@app/features/projects/projects';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  createSearchParams,
  SplitRouter,
  useNavigate,
  usePane,
  useParams,
  useRouteParams,
  useSplitRouter,
} from '@app/lib/split-router';
import { projectDetailRoute } from '@app/routes/routes';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { SidePanel } from '@components/app/side-panel';
import { SplitBackButton } from '@components/app/split-layout/components/SplitHeader';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  AppView,
  RedirectSplit,
  withAuth,
} from '@components/app/split-layout/split-router/app-route-shell';
import { useViewRestoration } from '@components/app/split-layout/view-restoration';
import { viewRestorationKey } from '@components/app/split-layout/view-restoration-key';
import { enableTimeTracking } from '@core/constant/featureFlags';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMethodRegistration } from '@core/orchestrator';
import { createComputed, createSignal, Show } from 'solid-js';
import { TasksDetailView } from './components/TasksDetailView';
import { projectDetailSearch } from './project-detail-search';
import { projectDiscussionOpener } from './project-discussion-opener';
import { TasksView } from './tasks-view';
import { TasksViewSkeleton } from './tasks-view-skeleton';
import type { TasksTimeView } from './time-view';
import type { TaskCreateOptions } from './types';

function TasksLegacyRouteView() {
  const params = useParams<{ taskId?: string; projectId?: string }>();
  return (
    <Show when={params.taskId}>
      {(taskId) => (
        <RedirectSplit to={{ type: 'task', id: taskId() }} mergeHistory />
      )}
    </Show>
  );
}

export const TasksRouteView = withAuth(() => {
  useViewRestoration();
  const params = useParams<{ taskId?: string; projectId?: string }>();
  const pane = usePane();
  const router = useSplitRouter();
  const workspaceKey = () =>
    viewRestorationKey('tasks', router.entry(pane())?.location);
  return (
    <AppView
      id="tasks"
      detailInlineOnly
      detailRequested={() =>
        typeof params.taskId === 'string' && !params.projectId
      }
      detailFallback={<TasksLegacyRouteView />}
    >
      {/* Each dock destination restores its own entry state on activation. */}
      <Show keyed when={workspaceKey()}>
        {(_workspaceKey) => <TasksView />}
      </Show>
    </AppView>
  );
}, TasksViewSkeleton);

export function ProjectTaskRouteView() {
  const params = useParams<{
    projectId: string;
    section: ProjectSection;
    taskId: string;
  }>();
  const openTask = useOpenProjectTask({
    projectId: () => params.projectId,
    section: () => params.section,
  });
  return (
    <Projects>
      <ProjectTask
        projectId={params.projectId}
        taskId={params.taskId}
        onOpenTask={(task, options) => openTask(task.id, options)}
      />
    </Projects>
  );
}

/**
 * A task opened in its project's pane. It creates tasks as the project's list
 * does, so a subtask made from it stays in the project.
 */
function ProjectTask(props: {
  projectId: string;
  taskId: string;
  onOpenTask: ProjectTasksProviderProps['onOpenTask'];
}) {
  const context = useProjectsContext();
  const source = context.createProjectSource(() => props.projectId);
  const commands = context.createCommands();
  const layout = useSplitLayout();
  const canCreateTask = () => {
    const project = source.project();
    return project !== undefined && canEditProject(project);
  };
  const createTask = (options?: TaskCreateOptions) =>
    openProjectTaskComposer(layout, commands, props.projectId, options);
  return (
    <ProjectTasksProvider
      projectId={props.projectId}
      source={source}
      onOpenTask={props.onOpenTask}
      onCreateTask={canCreateTask() ? createTask : undefined}
    >
      <TasksDetailView task={{ id: props.taskId }} breadcrumbOrder={2} />
    </ProjectTasksProvider>
  );
}

/** A task opened from My week or Team; closing it returns to that week. */
export function TasksTimeTaskRouteView() {
  const params = useParams<{ timeView: TasksTimeView; taskId: string }>();
  return (
    <TasksDetailView task={{ id: params.taskId }} listNavigation={false} />
  );
}

export function ProjectDetailRouteView() {
  const params = useRouteParams(projectDetailRoute);
  const [search] = createSearchParams(projectDetailSearch);
  const navigate = useNavigate();
  const orchestrator = useGlobalBlockOrchestrator();
  const timeFlag = useFeatureFlag(enableTimeTracking);
  const [navigationRequest, setNavigationRequest] = createSignal<number>();
  // Notifications and links aim a project that is already open through its
  // block handle; without one the click only brings this pane forward.
  createComputed(() => {
    const projectId = params.projectId;
    const handle = orchestrator.registerBlockHandle('initiative', projectId);
    const shownSection = () => shownProjectSection(params.section, timeFlag());
    createMethodRegistration(() => handle, {
      goToLocationFromParams: projectDiscussionOpener({
        shown: () => ({
          section: shownSection(),
          discussionId: search.discussionId,
        }),
        // Moving between messages on Overview adds no history; coming from
        // another section does, so Back returns to it.
        open: (discussionId) =>
          navigate(
            {
              route: projectDetailRoute,
              params: { projectId, section: 'overview' },
            },
            {
              replace: shownSection() === 'overview',
              search: { project: { discussionId: [discussionId] } },
            }
          ),
        landAgain: () => setNavigationRequest((count) => (count ?? 0) + 1),
      }),
    });
  });
  return (
    <>
      <ProjectBreadcrumb
        entry={{
          value: `initiative:${params.projectId}`,
          data: { type: 'initiative', id: params.projectId },
        }}
        order={1}
      />
      <SplitRouter.Outlet
        fallback={() => (
          <SidePanel.Root floating defaultOpen={false}>
            <SplitHeaderScope.Pane
              when={isTouchDevice()}
              leading={<SplitBackButton />}
            >
              <ProjectDetail
                route={{
                  id: params.projectId,
                  section: params.section,
                  discussionId: search.discussionId,
                }}
                navigationRequest={navigationRequest()}
              />
            </SplitHeaderScope.Pane>
          </SidePanel.Root>
        )}
      />
    </>
  );
}
