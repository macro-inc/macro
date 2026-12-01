import { ArtifactSurface } from '@app/features/block-artifact/components/artifact-surface';
import {
  decodePropDeclarations,
  propsForPage,
  sceneForPage,
} from '@app/features/block-artifact/core/embed-settings';
import { useArtifact } from '@app/features/block-artifact/queries/artifact';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { enableArtifacts } from '@core/constant/featureFlags';
import { createMemo, Match, Switch } from 'solid-js';
import type { CanvasEmbedViewProps } from '../components/embed-view';

function Notice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-4 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

/**
 * An artifact shown live on the canvas: the scene its node keeps in
 * `subpath` and the props it sets, keeping only those the current version
 * still declares. It takes input only while the reader interacts with it.
 */
export function CanvasArtifactEmbed(props: CanvasEmbedViewProps) {
  const flag = useFeatureFlag(enableArtifacts);
  const artifact = useArtifact(() => props.geometry.documentId);

  // A refetch that changes nothing the page gets leaves the frame alone.
  const page = createMemo(
    () => {
      if (!artifact.isSuccess) return undefined;
      const { declares, scenes } = artifact.data.current;
      return {
        scene: sceneForPage(scenes, props.geometry.subpath),
        props: propsForPage(
          decodePropDeclarations(declares.props),
          props.geometry.props ?? {}
        ),
      };
    },
    undefined,
    { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) }
  );

  return (
    <Switch fallback={<Notice text={t('artifacts.loading')} />}>
      <Match when={!flag().loading && !flag().enabled}>
        <Notice text={t('artifacts.unavailable')} />
      </Match>
      <Match when={artifact.isError}>
        <Notice text={t('artifacts.loadFailed')} />
      </Match>
      <Match when={!flag().loading && page()}>
        {(page) => (
          <ArtifactSurface
            documentId={props.geometry.documentId}
            scene={page().scene}
            props={page().props}
            host="embed"
            interactive={props.active}
          />
        )}
      </Match>
    </Switch>
  );
}
