import { t } from '@app/lib/i18n';
import { useBlockId } from '@core/block';
import { toast } from '@core/component/Toast/Toast';
import { useCanEdit } from '@core/signal/permissions';
import { Show } from 'solid-js';
import { ArtifactSurface } from '../components/artifact-surface';
import { VersionBanner } from '../components/version-banner';
import type { ArtifactSelection } from '../primitives/create-artifact-selection';
import { useArtifact, useRestoreArtifactVersion } from '../queries/artifact';

/** The page of the version and scene the block shows, in Macro's frame. */
export function ArtifactView(props: { selection: ArtifactSelection }) {
  const blockId = useBlockId();
  const canEdit = useCanEdit();
  const artifact = useArtifact(() => blockId);
  const restore = useRestoreArtifactVersion(() => blockId);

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
      <div class="relative min-h-0 flex-1">
        <ArtifactSurface
          documentId={blockId}
          version={props.selection.version()}
          scene={props.selection.scene()}
          host="page"
        />
      </div>
    </div>
  );
}
