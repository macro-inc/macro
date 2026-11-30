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
 * preview holds until another notification, or the same one again, is opened.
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
  const [chosen, setChosen] = createSignal<{
    location: string;
    section: ProjectSection;
  }>();
  const chosenSection = () => {
    const choice = chosen();
    return choice?.location === location() ? choice.section : undefined;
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
                  setChosen({ location: location(), section })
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
