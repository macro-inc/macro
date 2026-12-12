import { t } from '@app/lib/i18n';
import { useNavigate, usePaneHistory } from '@app/lib/split-router';
import { projectDetailRoute, tasksProjectsRoute } from '@app/routes/routes';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { SplitPanel } from '@components/app/split-panel';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import SplitIcon from '@icon/system/regular/square-half.svg';
import { createEffect } from 'solid-js';
import type { ProjectDetail } from './core/project';
import { type ProjectRoute, projectRouteId } from './core/route';
import {
  failedProjectDraft,
  type ProjectComposerDraft,
  type ProjectComposerSubmission,
} from './primitives/create-project';
import { Projects } from './projects';
import { CreateProject } from './views/create-project';

/** A split opened moments ago joins the router after it mounts; earlier navigation is dropped. */
function useRedirectOnceRouted(redirect: () => void) {
  const routed = usePaneHistory();
  let redirected = false;
  createEffect(() => {
    if (redirected || !routed()) return;
    redirected = true;
    redirect();
  });
}

export function ProjectsListView() {
  const navigate = useNavigate();
  useRedirectOnceRouted(() =>
    navigate(
      { route: tasksProjectsRoute, params: { projectsTab: 'projects' } },
      { replace: true }
    )
  );
  return null;
}

/** Project links restore the same Tasks workspace and breadcrumb navigation. */
export function ProjectView(props: { route: ProjectRoute }) {
  const navigate = useNavigate();
  useRedirectOnceRouted(() =>
    navigate(
      {
        route: projectDetailRoute,
        params: { projectId: props.route.id, section: props.route.section },
      },
      {
        replace: true,
        search: {
          tasks: { tab: ['projects'] },
          project: props.route.discussionId
            ? { discussionId: [props.route.discussionId] }
            : {},
        },
      }
    )
  );
  return null;
}

/**
 * The composer is gone before the server answers, so the outcome touches
 * none of its panel state. Like task creation, success offers to open the
 * project through the layout's guarded open rather than navigating away
 * from wherever the user has gone since.
 */
async function settleProjectSubmission(
  { draft, result }: ProjectComposerSubmission,
  layout: Pick<
    ReturnType<typeof useSplitLayout>,
    'openWithSplit' | 'popoverSplit'
  >
) {
  let project: ProjectDetail;
  try {
    project = await result;
  } catch (error) {
    layout.popoverSplit({
      type: 'component',
      id: 'project-compose',
      params: { initialDraft: failedProjectDraft(draft, error) },
    });
    return;
  }
  const open = (preferNewSplit: boolean) =>
    layout.openWithSplit(
      {
        type: 'component',
        id: projectRouteId({ id: project.id, section: 'overview' }),
      },
      { referredFrom: null, preferNewSplit }
    );
  toast.success(t('tasksView.projectCreated'), {
    dismissStyle: 'icon',
    actions: [
      {
        label: t('entityActions.toastOpenSplit'),
        icon: SplitIcon,
        trailingIcon: true,
        variant: 'secondary',
        onClick: () => open(true),
      },
      {
        label: t('entityActions.open'),
        icon: ArrowSquareOutIcon,
        trailingIcon: true,
        onClick: () => open(false),
      },
    ],
  });
}

export function CreateProjectView(props: {
  initialDraft?: ProjectComposerDraft;
}) {
  const layout = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  createEffect(() => panel.handle.setDisplayName(t('viewMenus.newProject')));
  // A full composer returns its split to Projects; a submitted one also
  // leaves history, so Back does not reopen an empty composer.
  const close = (mergeHistory?: boolean) => {
    if (panel.handle.isPopover()) {
      panel.handle.close();
      return;
    }
    layout.replaceSplit({
      content: { type: 'component', id: 'tasks-projects' },
      mergeHistory,
    });
  };
  return (
    <Projects>
      <SplitPanel.Root class="bg-transparent">
        <SplitPanel.Body>
          <CreateProject
            initialDraft={props.initialDraft}
            onContinueInSplit={
              panel.handle.isPopover()
                ? (initialDraft) => {
                    layout.openWithSplit(
                      {
                        type: 'component',
                        id: 'project-compose',
                        params: { initialDraft },
                      },
                      { preferNewSplit: true }
                    );
                    panel.handle.close();
                  }
                : undefined
            }
            onClose={() => close()}
            onSubmit={(submission) => {
              close(true);
              fireAndForget(
                settleProjectSubmission(submission, layout),
                'projects'
              );
            }}
          />
        </SplitPanel.Body>
      </SplitPanel.Root>
    </Projects>
  );
}
