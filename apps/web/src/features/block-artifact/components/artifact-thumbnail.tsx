/**
 * A small live preview of an artifact for its card on the Artifacts page:
 * the current version's page, laid out at a window's size and scaled down to
 * the card, taking no input. It runs only while the card is in view and the
 * page's slots allow (`createPreviewSlotPool`); otherwise, while it loads,
 * and when it cannot be shown, the card shows a placeholder.
 */

import { TraceFlow, useFlow } from '@app/observability/flow';
import { createNearViewport } from '@core/util/nearViewport';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { createElementSize } from '@solid-primitives/resize-observer';
import { cn } from '@ui';
import { createEffect, createSignal, on, Show } from 'solid-js';
import type { ArtifactViewFetcher } from '../primitives/create-artifact-frame';
import type { PreviewSlotPool } from '../primitives/create-preview-slots';
import { fetchArtifactView } from '../queries/artifact';
import { ArtifactSurface } from './artifact-surface';

/** The window a preview lays its page out in, before scaling it to the card. */
const PREVIEW_WIDTH = 1024;
const PREVIEW_HEIGHT = 640;

/**
 * How near the visible part of the list a card must be to run its page: in
 * view, or a quarter of the list's height away, so a short scroll does not
 * reload it.
 */
const PREVIEW_MARGIN = '25% 0px';

/**
 * One live mount of a preview as a flow, from the frame mounting until the
 * page is ready: a phase of the Artifacts page's load when the card was in
 * view as it opened, else a trace of its own. `mount` counts the card's
 * mounts, so a card scrolled back to reads as a remount.
 */
function LivePreview(props: {
  documentId: string;
  mount: number;
  scale: number;
  onFailed(): void;
}) {
  return (
    <TraceFlow
      name="artifact.preview"
      attributes={{
        'artifact.id': props.documentId,
        'artifact.preview.mount': props.mount,
      }}
    >
      <PreviewPage {...props} />
    </TraceFlow>
  );
}

function PreviewPage(props: {
  documentId: string;
  scale: number;
  onFailed(): void;
}) {
  const flow = useFlow();
  const [ready, setReady] = createSignal(false);
  // The view request joins the mount's trace while it loads; a renewal
  // after the page is ready runs on its own.
  const fetchView: ArtifactViewFetcher = (documentId, version, scene) =>
    flow.run(() => fetchArtifactView(documentId, version, scene));
  return (
    <div
      class="absolute top-0 left-0 origin-top-left motion-safe:transition-opacity"
      classList={{ 'opacity-0': !ready() }}
      style={{
        width: `${PREVIEW_WIDTH}px`,
        height: `${PREVIEW_HEIGHT}px`,
        transform: `scale(${props.scale})`,
      }}
    >
      <ArtifactSurface
        documentId={props.documentId}
        host="embed"
        preview
        fetchView={fetchView}
        onLoadState={(state) => {
          setReady(state === 'ready');
          if (state === 'failed') props.onFailed();
        }}
      />
    </div>
  );
}

/**
 * The preview box, at the width its host gives it and a window's
 * proportions. It is a picture of the page: hidden from assistive tech and
 * the keyboard, which reach the card's own controls; a click or tap on it
 * opens the artifact.
 */
export function ArtifactThumbnail(props: {
  documentId: string;
  slots: PreviewSlotPool;
  onOpen(): void;
  class?: string;
}) {
  const [box, setBox] = createSignal<HTMLElement>();
  const [observe, near] = createNearViewport(PREVIEW_MARGIN);
  // A page that couldn't be shown gives its slot to the next card, and
  // tries again once the card comes back into view.
  const [failed, setFailed] = createSignal(false);
  createEffect(
    on(near, (isNear) => {
      if (!isNear) setFailed(false);
    })
  );
  const live = props.slots.claim(() => near() && !failed());
  const size = createElementSize(box);
  const scale = () => (size.width ?? 0) / PREVIEW_WIDTH;
  let mounts = 0;
  return (
    <div
      ref={(element) => {
        setBox(element);
        observe(element);
      }}
      aria-hidden="true"
      class={cn(
        'relative flex aspect-[16/10] shrink-0 items-center justify-center overflow-hidden',
        props.class
      )}
    >
      <SquaresFour class="size-5 text-ink-extra-muted" />
      <Show when={live() && scale() > 0}>
        {(_) => {
          // Runs once each time the page mounts.
          mounts += 1;
          return (
            <LivePreview
              documentId={props.documentId}
              mount={mounts}
              scale={scale()}
              onFailed={() => setFailed(true)}
            />
          );
        }}
      </Show>
      {/* Beside the frame, not around it: a button may not hold one. */}
      <button
        type="button"
        tabIndex={-1}
        class="absolute inset-0"
        onClick={() => props.onOpen()}
      />
    </div>
  );
}
