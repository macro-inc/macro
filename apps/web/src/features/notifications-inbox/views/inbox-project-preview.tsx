import { ViewBreadcrumbs } from '@app/components/view-shell';
import type { ProjectSection } from '@app/features/projects/core/project';
import { ProjectDetail } from '@app/features/projects/project-detail';
import { PreviewFrame } from '@components/app/PreviewPanel';
import type { PreviewBlockTarget } from '@components/app/previewTarget';
import { SidePanel } from '@components/app/side-panel';
import type { SplitPanelContextType } from '@components/app/split-layout/context';
import { ListEntityMetadataQueryProvider } from '@entity';
import { createSignal } from 'solid-js';

type InboxProjectPreviewProps = {
  target: PreviewBlockTarget;
  navigationRequest: number;
  splitPanelContext: SplitPanelContextType;
  onDelete: () => void;
};

/**
 * The project detail in the preview, at the discussion message its
 * notification names, as Home previews a project. A section chosen in the
 * preview holds until a row is shown, or the same one chosen again.
 */
export function InboxProjectPreview(props: InboxProjectPreviewProps) {
  const id = () => props.target.blockId;
  const value = () => `initiative:${id()}`;
  const discussionId = (): string | undefined => {
    const params = props.target.params;
    if (!params || !('discussionId' in params)) return undefined;
    return typeof params.discussionId === 'string'
      ? params.discussionId
      : undefined;
  };
  const location = () =>
    `${id()}:${discussionId() ?? ''}:${props.navigationRequest}`;
  // Each row shown, or shown again, is a new target or request; a section
  // chosen for one never carries over to the next.
  const [chosen, setChosen] = createSignal<{
    target: PreviewBlockTarget;
    request: number;
    section: ProjectSection;
  }>();
  const chosenSection = () => {
    const choice = chosen();
    if (choice?.target !== props.target) return undefined;
    if (choice.request !== props.navigationRequest) return undefined;
    return choice.section;
  };

  return (
    <PreviewFrame
      splitPanelContext={props.splitPanelContext}
      hideHeader
      locationKey={location}
    >
      <ListEntityMetadataQueryProvider>
        <ViewBreadcrumbs.Root value={value()} onChange={() => {}}>
          <SidePanel.Root>
            <div class="flex h-full min-h-0 flex-col">
              <ProjectDetail
                navigationRequest={props.navigationRequest}
                route={{
                  id: id(),
                  section: chosenSection() ?? 'overview',
                  discussionId: chosenSection() ? undefined : discussionId(),
                }}
                breadcrumb={{
                  entry: {
                    value: value(),
                    data: { type: 'initiative', id: id() },
                  },
                  order: 0,
                }}
                onSectionChange={(section) =>
                  setChosen({
                    target: props.target,
                    request: props.navigationRequest,
                    section,
                  })
                }
                onDelete={props.onDelete}
              />
            </div>
          </SidePanel.Root>
        </ViewBreadcrumbs.Root>
      </ListEntityMetadataQueryProvider>
    </PreviewFrame>
  );
}
