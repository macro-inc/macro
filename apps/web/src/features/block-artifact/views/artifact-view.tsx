import { t } from '@app/lib/i18n';
import { useSidePanel } from '@components/app/side-panel';
import { useBlockId } from '@core/block';
import { toast } from '@core/component/Toast/Toast';
import { useCanEdit } from '@core/signal/permissions';
import { useNavigate } from '@solidjs/router';
import { Show } from 'solid-js';
import { APPROVAL_SECTION_IDS } from '../components/access-sections';
import { ArtifactSurface } from '../components/artifact-surface';
import { SharedReadsBar } from '../components/shared-reads-bar';
import { VersionBanner } from '../components/version-banner';
import type { ArtifactPresentation } from '../primitives/create-artifact-presentation';
import type { ArtifactSelection } from '../primitives/create-artifact-selection';
import { useArtifact, useRestoreArtifactVersion } from '../queries/artifact';
import { useRefreshes, waitingRefreshCount } from '../queries/refresh';
import { useSharedReads, waitingCount } from '../queries/shared-reads';

/**
 * The page of the version and scene the block shows, in Macro's frame. Only
 * the frame goes full screen when the person presents it; the banners above
 * stay in the block.
 */
export function ArtifactView(props: {
  selection: ArtifactSelection;
  presentation: ArtifactPresentation;
}) {
  const navigate = useNavigate();
  const blockId = useBlockId();
  const canEdit = useCanEdit();
  const artifact = useArtifact(() => blockId);
  const restore = useRestoreArtifactVersion(() => blockId);
  const sharedReads = useSharedReads(() => blockId);
  const panel = useSidePanel();
  const refreshes = useRefreshes(() => blockId);
  const waiting = () =>
    waitingCount(sharedReads.isSuccess ? sharedReads.data : undefined) +
    waitingRefreshCount(refreshes.isSuccess ? refreshes.data : undefined);

  // Review opens the Details side panel (the details sheet on touch) with
  // the sections that hold what waits.
  const reviewApprovals = () => {
    if (!panel) return;
    const open = panel.openSectionIds();
    panel.setOpenSectionIds([
      ...open.filter((id) => !APPROVAL_SECTION_IDS.includes(id)),
      ...APPROVAL_SECTION_IDS,
    ]);
    panel.setIsOpen(true);
  };

  const current = () =>
    artifact.isSuccess ? artifact.data.current.number : undefined;
  const olderVersion = () => {
    const shown = props.selection.version();
    return shown !== undefined && shown !== current() ? shown : undefined;
  };

  const restoreShown = async (version: number) => {
    const baseVersion = current();
    if (baseVersion === undefined) return;
    try {
      const restored = await restore.mutateAsync({ version, baseVersion });
      props.selection.showVersion(undefined);
      toast.success(t('artifacts.restored', { number: version }), {
        subtext: t('artifacts.version', { number: restored.number }),
      });
    } catch {
      toast.failure(t('artifacts.restoreFailed'));
    }
  };

  return (
    <div class="flex size-full min-h-0 flex-col">
      <Show when={waiting() > 0}>
        <SharedReadsBar count={waiting()} onReview={reviewApprovals} />
      </Show>
      <Show when={olderVersion()}>
        {(version) => (
          <VersionBanner
            version={version()}
            canRestore={canEdit()}
            restoring={restore.isPending}
            onShowCurrent={() => props.selection.showVersion(undefined)}
            onRestore={() => restoreShown(version())}
          />
        )}
      </Show>
      <div ref={props.presentation.attach} class="relative min-h-0 flex-1">
        <ArtifactSurface
          documentId={blockId}
          version={props.selection.version()}
          scene={props.selection.scene()}
          host="page"
          presenting={props.presentation.presenting()}
          onLinkOnly={() =>
            navigate(`/artifact/${encodeURIComponent(blockId)}/public`, {
              replace: true,
            })
          }
        />
      </div>
    </div>
  );
}
