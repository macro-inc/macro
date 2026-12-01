import { liveThemeMode } from '@app/features/theme/signals/themeSignals';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { createEffect, Match, on, Switch } from 'solid-js';
import { createArtifactFrame } from '../primitives/create-artifact-frame';
import { fetchArtifactView } from '../queries/artifact';
import { ArtifactFrame } from './artifact-frame';

/** Where an artifact's page shows. */
export type ArtifactHost = 'page' | 'embed';

export type ArtifactSurfaceProps = {
  documentId: string;
  /** The version to show; the current one when `undefined`. */
  version?: number;
  /** The scene to open; `index.html` when `undefined`. */
  scene?: string;
  /** The props an embed sets, which the page reads as `macro.props`. */
  props?: Record<string, unknown>;
  /** `page` for the artifact's own block, `embed` inside a document. */
  host: ArtifactHost;
  /** `false` shows the page live but lets it take no input (a phone embed). */
  interactive?: boolean;
  /** The height of the page's content, whenever the page reports it. */
  onContentHeight?: (height: number) => void;
  /** The version the frame shows, once it is known. */
  onVersion?: (version: number) => void;
};

function Notice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

/**
 * One artifact page in Macro's frame: the content token and its renewal, the
 * theme, and the runtime bridge that performs the page's requests. The
 * artifact block and a document embed both show a page through this.
 */
export function ArtifactSurface(props: ArtifactSurfaceProps) {
  const frame = createArtifactFrame({
    documentId: () => props.documentId,
    version: () => props.version,
    scene: () => props.scene,
    theme: liveThemeMode,
    fetchView: fetchArtifactView,
  });
  usePending('artifact.view', frame.loading);
  usePending('artifact.frame', () => !frame.loading() && !frame.ready());

  createEffect(
    on(frame.version, (version) => {
      if (version !== undefined) props.onVersion?.(version);
    })
  );

  return (
    <Switch>
      <Match when={frame.error()}>
        <Notice text={t('artifacts.loadFailed')} />
      </Match>
      <Match when={frame.src()}>
        {(src) => (
          <div
            class="relative size-full"
            classList={{ 'pointer-events-none': props.interactive === false }}
          >
            <ArtifactFrame
              src={src()}
              title={t('artifacts.frameTitle')}
              onLoad={frame.attach}
            />
          </div>
        )}
      </Match>
      <Match when={frame.loading()}>
        <Notice text={t('artifacts.loading')} />
      </Match>
    </Switch>
  );
}
