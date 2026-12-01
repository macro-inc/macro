import { liveThemeMode } from '@app/features/theme/signals/themeSignals';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useBlockId } from '@core/block';
import { toast } from '@core/component/Toast/Toast';
import { useCanEdit } from '@core/signal/permissions';
import { Match, Show, Switch } from 'solid-js';
import { ArtifactFrame } from '../components/artifact-frame';
import { SharedReadsBar } from '../components/shared-reads-bar';
import { VersionBanner } from '../components/version-banner';
import { createArtifactFrame } from '../primitives/create-artifact-frame';
import type { ArtifactSelection } from '../primitives/create-artifact-selection';
import { useArtifactShare } from '../primitives/use-artifact-share';
import {
  fetchArtifactView,
  useArtifact,
  useRestoreArtifactVersion,
} from '../queries/artifact';
import { useSharedReads, waitingCount } from '../queries/shared-reads';

/** The page of the version and scene the block shows, in Macro's frame. */
export function ArtifactView(props: { selection: ArtifactSelection }) {
  const blockId = useBlockId();
  const canEdit = useCanEdit();
  const artifact = useArtifact(() => blockId);
  const restore = useRestoreArtifactVersion(() => blockId);
  const sharedReads = useSharedReads(() => blockId);
  const reviewSharedReads = useArtifactShare(blockId, true);
  const waiting = () =>
    waitingCount(sharedReads.isSuccess ? sharedReads.data : undefined);

  const frame = createArtifactFrame({
    documentId: () => blockId,
    version: props.selection.version,
    scene: props.selection.scene,
    theme: liveThemeMode,
    fetchView: fetchArtifactView,
  });
  usePending('artifact.view', frame.loading);
  usePending('artifact.frame', () => !frame.loading() && !frame.ready());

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
        <SharedReadsBar count={waiting()} onReview={reviewSharedReads} />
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
      <div class="relative min-h-0 flex-1">
        <Switch>
          <Match when={frame.error()}>
            <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
              {t('artifacts.loadFailed')}
            </div>
          </Match>
          <Match when={frame.src()}>
            {(src) => (
              <ArtifactFrame
                src={src()}
                title={t('artifacts.frameTitle')}
                onLoad={frame.attach}
              />
            )}
          </Match>
          <Match when={frame.loading()}>
            <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
              {t('artifacts.loading')}
            </div>
          </Match>
        </Switch>
      </div>
    </div>
  );
}
