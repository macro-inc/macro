/**
 * Compact header chip for the session's linked Macro project: its name,
 * opening the project in a split. While the preview loads, or when the viewer
 * cannot see the project, it reads "Project" and still opens it.
 */

import { useSplitLayout } from '@components/app/split-layout/layout';
import { PopupPreview } from '@core/component/DocumentPreview';
import { EntityIcon } from '@core/component/EntityIcon';
import { HoverCard } from '@core/component/HoverCard';
import { openInNewSplitForMention } from '@core/util/openInNewSplit';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import { Layer } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Suspense } from 'solid-js';
import { ChipShell } from './AgentSessionChipShell';

function ProjectChipButton(props: {
  projectId: string;
  name?: string;
}): JSX.Element {
  const { openWithSplit } = useSplitLayout();
  const navHandlers = useSplitNavigationHandler<HTMLButtonElement>((event) => {
    event.stopPropagation();
    openWithSplit(
      { type: 'initiative', id: props.projectId },
      { preferNewSplit: openInNewSplitForMention(event.shiftKey, true) }
    );
  });
  const label = () => props.name?.replaceAll('\n', ' ').trim() || 'Project';

  return (
    <button
      type="button"
      data-agent-project={props.projectId}
      title={props.name ?? 'Open project'}
      {...navHandlers}
    >
      <ChipShell>
        <EntityIcon targetType="initiative" size="xs" />
        <span class="min-w-0 truncate">{label()}</span>
      </ChipShell>
    </button>
  );
}

function PreviewedProjectChip(props: { projectId: string }): JSX.Element {
  const [preview] = useItemPreview(() => ({
    id: props.projectId,
    type: 'initiative',
  }));
  const name = () => {
    const item = preview();
    return isAccessiblePreviewItem(item) ? item.name : undefined;
  };

  return (
    <HoverCard
      triggerClass="min-w-0 max-w-full"
      disabled={name() === undefined}
      trigger={<ProjectChipButton projectId={props.projectId} name={name()} />}
      content={
        <PopupPreview
          mouseEnter={() => {}}
          mouseLeave={() => {}}
          documentInfo={{
            id: props.projectId,
            type: 'initiative',
            params: {},
            isOpenable: true,
          }}
        />
      }
    />
  );
}

export function AgentProjectChip(props: { projectId: string }): JSX.Element {
  return (
    <Layer depth={2}>
      <Suspense fallback={<Skeleton.Chip label="Loading project" />}>
        <PreviewedProjectChip projectId={props.projectId} />
      </Suspense>
    </Layer>
  );
}
