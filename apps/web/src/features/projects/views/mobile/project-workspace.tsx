import { TasksFilterDrawer } from '@app/features/tasks-view/components/TasksFilterDrawer';
import { TasksViewMenu } from '@app/features/tasks-view/components/TasksViewMenu';
import { TasksContent } from '@app/features/tasks-view/tasks-content';
import { ProjectTimeEntry } from '@app/features/time-tracking/project-time';
import { t } from '@app/lib/i18n';
import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { Property } from '@property';
import { AssigneeEditorProvider } from '@property/agent-assignee/assignee-editor-context';
import { createElementSize } from '@solid-primitives/resize-observer';
import { createSignal, Show } from 'solid-js';
import { AddProjectTasks } from '../../add-project-tasks';
import { ProjectProgress } from '../../components/project-progress';
import type { ProjectWorkspaceProps } from '../../context/project-workspace';
import { canEditProject } from '../../core/project';
import { ProjectTasksProvider } from '../../project-tasks-provider';
import { ProjectSummary } from '../shared/project-summary';
import { ProjectTasksEmptyState } from '../shared/project-tasks-empty-state';
import { ProjectWorkspaceLayout } from '../shared/project-workspace-layout';
import { MobileProjectDescription } from './project-description';
import { MobileProjectFilesSection } from './project-files-section';

export function MobileProjectWorkspace(props: ProjectWorkspaceProps) {
  const [scroller, setScroller] = createSignal<HTMLDivElement>();
  const [summary, setSummary] = createSignal<HTMLDivElement>();
  const [files, setFiles] = createSignal<HTMLDivElement>();
  const [heading, setHeading] = createSignal<HTMLDivElement>();
  const [description, setDescription] = createSignal<HTMLDivElement>();
  const viewportSize = createElementSize(scroller);
  const summarySize = createElementSize(summary);
  const filesSize = createElementSize(files);
  const headingSize = createElementSize(heading);
  const descriptionHeight = () => {
    const viewport = viewportSize.height;
    const heading = headingSize.height;
    const summaryElement = summary();
    const descriptionElement = description();
    // Only subscribes: any change in the summary, the description's included,
    // reruns this. Its height is read below together with the description's.
    if (
      !viewport ||
      summarySize.height == null ||
      heading == null ||
      !summaryElement ||
      !descriptionElement
    )
      return undefined;
    // The summary without its description, read from one layout. Separate
    // observers report the summary and the description at different moments,
    // and the line limit written between them made the pair disagree by the
    // description's own change, so a collapsed description flipped between
    // two limits every frame.
    const otherSummary =
      summaryElement.getBoundingClientRect().height -
      descriptionElement.getBoundingClientRect().height;
    // Reserve chrome, the Tasks heading, and 24px of the first row before
    // choosing a line limit. When the Files section sits in between, its
    // heading is as tall as the Tasks heading, so this leaves it peeking
    // instead. Its file list is left out on purpose: the limit would pin at
    // its minimum and re-clamp as the list loads or a subfolder opens.
    return (
      viewport - otherSummary - heading - FloatRegions.hostHeight() - 16 - 24
    );
  };
  return (
    // The project's Assignees menu, in its pills and Properties, is the
    // touch sheet.
    <AssigneeEditorProvider editor={Property.SheetEditor}>
      <ProjectWorkspaceLayout {...props}>
        <ProjectTasksProvider
          projectId={props.project.id}
          source={props.source}
          onOpenTask={props.onOpenTask}
          onCreateTask={
            canEditProject(props.project) ? props.onCreateTask : undefined
          }
        >
          <div
            ref={setScroller}
            class="h-full min-h-0 w-full overflow-y-auto overscroll-none pb-[calc(max(var(--safe-bottom,0px),var(--mobile-content-inset-bottom,0px))+16px)]"
          >
            <div
              ref={setSummary}
              class="px-5 pt-[calc(var(--mobile-content-inset-top,0px)+1rem)] pb-8"
            >
              <ProjectSummary {...props}>
                <MobileProjectDescription
                  ref={setDescription}
                  availableHeight={descriptionHeight()}
                >
                  {props.description}
                </MobileProjectDescription>
                {props.discussion}
                <div class="mt-3 empty:hidden">
                  <ProjectTimeEntry
                    project={props.project}
                    onOpenTask={props.onOpenTask}
                  />
                </div>
              </ProjectSummary>
            </div>
            {/* Measured even when the flag hides the section: it is 0 high then. */}
            <div ref={setFiles}>
              <MobileProjectFilesSection
                project={props.project}
                commands={props.commands}
              />
            </div>
            <section aria-label={t('nav.tasks')}>
              <div ref={setHeading} class="flex h-14 items-center gap-2 px-4">
                <ProjectProgress project={props.project} size="md" />
                <h2 class="text-base font-semibold">{t('nav.tasks')}</h2>
                <span class="text-sm text-ink-muted">
                  {t('common.progressTasksDone', {
                    completed: props.project.completedTaskCount ?? 0,
                    count:
                      props.project.taskCount ?? props.project.taskIds.length,
                  })}
                </span>
                <div class="ml-auto">
                  <TasksFilterDrawer />
                </div>
                <TasksViewMenu />
              </div>
              <Show
                when={props.project.taskIds.length > 0}
                fallback={<ProjectTasksEmptyState project={props.project} />}
              >
                <TasksContent
                  scrollContainer={scroller()}
                  scrollStart={
                    (summarySize.height ?? 0) +
                    (filesSize.height ?? 0) +
                    (headingSize.height ?? 0) +
                    4
                  }
                />
              </Show>
            </section>
            <Show when={canEditProject(props.project)}>
              <AddProjectTasks
                project={props.project}
                onCreateTask={props.onCreateTask}
              />
            </Show>
          </div>
        </ProjectTasksProvider>
      </ProjectWorkspaceLayout>
    </AssigneeEditorProvider>
  );
}
