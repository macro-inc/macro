/**
 * An artifact's live page as a Home widget, as both Home views show it: the frame through
 * `ArtifactSurface host="embed"`, fitted to its content up to the view's
 * cap, the slot reserved at the height measured last time while it loads,
 * and that height saved again when it changes. The scene and props are the
 * widget's, held to what the current version declares, as for an embed.
 */

import { saveHomeWidgetHeight } from '@app/features/home-widgets/queries/home-widgets';
import { useFlow } from '@app/observability/flow';
import { debounce } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryReadyGate } from '@queries/gate';
import type { HomeWidget } from '@service-storage/home-widgets';
import { createEffect, createSignal, on, Show } from 'solid-js';
import {
  type ArtifactLoadState,
  ArtifactSurface,
} from '../../components/artifact-surface';
import {
  decodePropDeclarations,
  propsForPage,
  sceneForPage,
} from '../../core/embed-settings';
import {
  shouldSaveHeight,
  widgetHeight,
  widgetProps,
} from '../../core/home-widget-page';
import type { ArtifactViewFetcher } from '../../primitives/create-artifact-frame';
import { fetchArtifactView, useArtifact } from '../../queries/artifact';

/** How long a page's height must hold before it is saved. */
const SAVE_HEIGHT_DELAY_MS = 1500;

export function HomeWidgetPage(props: {
  widget: HomeWidget;
  /** The tallest it shows; taller content scrolls inside the page. */
  maxHeight: number;
  /** `false` on touch: the page shows live but takes no input. */
  interactive: boolean;
  onLoadState: (state: ArtifactLoadState) => void;
}) {
  const flow = useFlow();
  const artifact = useArtifact(() => props.widget.itemId);
  const [measured, setMeasured] = createSignal<number>();
  const current = () =>
    queryReadyGate(artifact) ? artifact.data.current : undefined;

  // Someone who can no longer open it gets no page: the widget collapses.
  createEffect(
    on(
      () => artifact.isError,
      (failed) => {
        if (failed) props.onLoadState('failed');
      }
    )
  );

  const saveHeight = debounce((height: number) => {
    if (!shouldSaveHeight(props.widget.settings.height, height)) return;
    fireAndForget(
      saveHomeWidgetHeight(props.widget, Math.ceil(height)),
      'artifact-home-widget'
    );
  }, SAVE_HEIGHT_DELAY_MS);

  const onContentHeight = (height: number) => {
    setMeasured(height);
    saveHeight(height);
  };

  // The view request joins the widget's load trace while it loads.
  const fetchView: ArtifactViewFetcher = (documentId, version, scene) =>
    flow.run(() => fetchArtifactView(documentId, version, scene));

  return (
    <div
      class="relative w-full"
      style={{
        height: `${widgetHeight(measured(), props.widget.settings.height, props.maxHeight)}px`,
      }}
    >
      <Show when={current()}>
        {(version) => (
          <ArtifactSurface
            documentId={props.widget.itemId}
            host="embed"
            scene={sceneForPage(
              version().scenes,
              props.widget.settings.scene ?? undefined
            )}
            props={propsForPage(
              decodePropDeclarations(version().declares.props),
              widgetProps(props.widget.settings.props)
            )}
            interactive={props.interactive}
            fetchView={fetchView}
            onContentHeight={onContentHeight}
            onLoadState={props.onLoadState}
          />
        )}
      </Show>
    </div>
  );
}
