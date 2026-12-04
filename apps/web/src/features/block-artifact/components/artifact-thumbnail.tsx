/**
 * The picture of an artifact's page for its card on the Artifacts page: the
 * image the storage service rendered of its current version. It is asked
 * for only once the card is near view, and kept once shown. While it loads,
 * when there is none (not rendered yet, or not one this person may see),
 * and when it can't be shown, the card shows a placeholder.
 */

import { createNearViewport } from '@core/util/nearViewport';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { cn } from '@ui';
import { createMemo, createSignal, onCleanup, Show } from 'solid-js';
import { useArtifactPreview } from '../queries/preview';

/**
 * How near the visible part of the list a card must be to ask for its
 * picture: in view, or a quarter of the list's height away, so a short
 * scroll finds it loaded.
 */
const PREVIEW_MARGIN = '25% 0px';

/** The picture, faded in once it has loaded. */
function PreviewImage(props: { blob: Blob }) {
  const [loaded, setLoaded] = createSignal(false);
  const [broken, setBroken] = createSignal(false);
  const src = createMemo(() => {
    const url = URL.createObjectURL(props.blob);
    onCleanup(() => URL.revokeObjectURL(url));
    return url;
  });
  return (
    <Show when={!broken()}>
      <img
        src={src()}
        alt=""
        decoding="async"
        class="absolute inset-0 size-full object-cover object-top motion-safe:transition-opacity"
        classList={{ 'opacity-0': !loaded() }}
        onLoad={() => setLoaded(true)}
        onError={() => setBroken(true)}
      />
    </Show>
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
  onOpen(): void;
  class?: string;
}) {
  const [observe, near] = createNearViewport(PREVIEW_MARGIN);
  const preview = useArtifactPreview(() => props.documentId, near);
  // Gated on the query's status: a pending query's data would suspend.
  const blob = () => (preview.isSuccess ? preview.data : null);
  return (
    <div
      ref={observe}
      aria-hidden="true"
      class={cn(
        'relative flex aspect-[16/10] shrink-0 items-center justify-center overflow-hidden',
        props.class
      )}
    >
      <SquaresFour class="size-5 text-ink-extra-muted" />
      <Show when={blob()} keyed>
        {(current) => <PreviewImage blob={current} />}
      </Show>
      <button
        type="button"
        tabIndex={-1}
        class="absolute inset-0"
        onClick={() => props.onOpen()}
      />
    </div>
  );
}
