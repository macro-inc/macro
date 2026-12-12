import { ProjectContentSkeleton } from '@app/features/projects/components/project-skeletons';
import { useProjectsContext } from '@app/features/projects/context/projects-context';
import {
  canDiscussProject,
  canEditProject,
} from '@app/features/projects/core/project';
import { useOpenProjectTask } from '@app/features/projects/open-project-task';
import { ProjectDiscussion } from '@app/features/projects/project-collaboration';
import { ProjectDescription } from '@app/features/projects/project-description';
import { Projects } from '@app/features/projects/projects';
import { ProjectTasksList } from '@app/features/projects/views/project-tasks-list';
import { ProjectSummary } from '@app/features/projects/views/shared/project-summary';
import type { ComposeTaskProps } from '@app/features/task-composer/core/types';
import type { TaskCreateOptions } from '@app/features/tasks-view/types';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { Match, Show, Switch } from 'solid-js';

export type DriveProjectInlineMode = 'tasks' | 'overview';

function DriveProjectInlineHost(props: {
  initiativeId: string;
  mode: DriveProjectInlineMode;
}) {
  const context = useProjectsContext();
  const source = context.createProjectSource(() => props.initiativeId);
  const commands = context.createCommands();
  const layout = useSplitLayout();
  const openTask = useOpenProjectTask({
    projectId: () => props.initiativeId,
    section: () => props.mode,
  });

  const createTask = (options?: TaskCreateOptions) => {
    const projectId = props.initiativeId;
    layout.popoverSplit({
      type: 'component',
      id: 'task-compose',
      params: {
        createTask: (
          ...args: Parameters<NonNullable<ComposeTaskProps['createTask']>>
        ) => commands.createTask(projectId, ...args),
        initialProjectId: projectId,
        initialDueDate: options?.dueDate,
        composerContext: options?.composerContext,
      },
    });
  };

  return (
    <Switch>
      <Match when={source.loading() && !source.project()}>
        <ProjectContentSkeleton section={props.mode} />
      </Match>
      <Match when={source.project()}>
        {(project) => (
          <Switch>
            <Match when={props.mode === 'tasks'}>
              <ProjectTasksList
                projectId={project().id}
                project={project()}
                source={source}
                onOpenTask={(task, options) => openTask(task.id, options)}
                onCreateTask={
                  canEditProject(project()) ? createTask : undefined
                }
              />
            </Match>
            <Match when={props.mode === 'overview'}>
              {/* Same inset as Projects' Overview and its skeleton, so
                  nothing moves when loading finishes. */}
              <div class="h-full overflow-y-auto px-6 pb-8 pt-12">
                <div class="mx-auto max-w-3xl">
                  <ProjectSummary
                    project={project()}
                    source={source}
                    commands={commands}
                    section="overview"
                    onOpenTask={(task, options) => openTask(task.id, options)}
                    onCreateTask={createTask}
                    description={null}
                    discussion={null}
                  >
                    <div aria-label={t('drive.projectDescriptionLabel')}>
                      <ProjectDescription
                        projectId={project().id}
                        canEdit={canEditProject(project())}
                      />
                    </div>
                    <ProjectDiscussion
                      projectId={project().id}
                      canWrite={canDiscussProject(project())}
                    />
                  </ProjectSummary>
                </div>
              </div>
            </Match>
          </Switch>
        )}
      </Match>
      <Match when={true}>
        <Show when={source.error()}>
          <p
            role="alert"
            class="flex h-full items-center justify-center p-6 text-sm text-ink-muted"
          >
            {t('drive.projectInlineLoadFailed')}
          </p>
        </Show>
      </Match>
    </Switch>
  );
}

/**
 * Renders a project's Tasks or Overview inline inside Drive while preserving
 * Drive's sidebar and breadcrumbs.
 */
export function DriveProjectInlineView(props: {
  initiativeId: string;
  mode: DriveProjectInlineMode;
}) {
  return (
    // Drive's "Create in folder" menu belongs to Files. Tasks and Overview keep
    // right-clicks and touch long-presses to their own menus, as in Projects.
    // The box fills the pane, so loading and error states are covered too.
    <div
      class="flex size-full min-h-0 min-w-0 flex-col"
      onContextMenu={(event) => event.stopPropagation()}
      onPointerDown={(event) => {
        if (event.pointerType !== 'mouse') event.stopPropagation();
      }}
    >
      <Projects>
        <DriveProjectInlineHost
          initiativeId={props.initiativeId}
          mode={props.mode}
        />
      </Projects>
    </div>
  );
}
