import { beginInteraction } from '@app/observability/flow';
import CaretLeft from '@icon/system/regular/caret-left.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import X from '@icon/system/regular/x.svg';
import {
  type ArtifactItem,
  type GraphicsEditor,
  presentationOrder,
} from '@macro-inc/graphics';
import { createMemo, createSignal, onCleanup, onMount, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import {
  type SlideTransition,
  slideFragmentSteps,
  slideTransition,
} from '../core/slide-document';
import { ArtifactFrame } from './artifact-frame';

const TRANSITION_MS = 400;

/** How a slide arrives, moving `direction` through the deck. */
function arrive(
  element: HTMLElement,
  transition: SlideTransition,
  direction: number
) {
  if (transition === 'none' || !direction) return;
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;

  const keyframes =
    transition === 'push'
      ? [
          { transform: `translateX(${direction * 100}%)` },
          { transform: 'translateX(0)' },
        ]
      : [{ opacity: 0 }, { opacity: 1 }];
  element.animate(keyframes, {
    duration: TRANSITION_MS,
    easing: 'cubic-bezier(0.2, 0, 0, 1)',
  });
}

/**
 * Full screen, stepping through the canvas's artifacts in presentation order,
 * or only those `only` keeps. A slide's fragments are revealed one step at a
 * time before the next slide.
 */
export function ArtifactPresentation(props: {
  editor: GraphicsEditor;
  startId: string;
  only?: (item: ArtifactItem) => boolean;
  onExit: () => void;
}) {
  let root!: HTMLDivElement;
  const [document_, setDocument] = createSignal(props.editor.document);
  onCleanup(props.editor.subscribeDocument(setDocument));

  const artifacts = createMemo(() => {
    const ordered = presentationOrder(document_());
    const only = props.only;
    return only ? ordered.filter(only) : ordered;
  });
  const [currentId, setCurrentId] = createSignal(props.startId);
  let lastIndex = 0;
  // A peer can delete or reorder what is on screen. Stay near the same place.
  const index = createMemo(() => {
    const found = artifacts().findIndex((item) => item.id === currentId());
    if (found !== -1) lastIndex = found;
    return found !== -1
      ? found
      : Math.min(lastIndex, Math.max(artifacts().length - 1, 0));
  });
  const current = createMemo(() => artifacts()[index()]);

  // The current slide's fragments: how many steps there are, and how many show.
  // Counted from the source, so a key pressed while the frame loads still
  // reveals the first fragment instead of skipping the slide.
  const fragments = createMemo(() => {
    const item = current();
    return item ? slideFragmentSteps(item.geometry.html) : 0;
  });
  // Steps belong to the slide they were taken on: one that takes the place of
  // a slide a peer deleted starts with nothing revealed.
  const [revealed, setRevealed] = createSignal({ id: props.startId, step: 0 });
  const step = () => (revealed().id === current()?.id ? revealed().step : 0);
  const setStep = (value: number) =>
    setRevealed({ id: current()?.id ?? '', step: value });
  let direction = 0;

  const go = (delta: number) => {
    const next = artifacts()[index() + delta];
    if (!next) return;
    direction = delta;
    // Going back arrives at the slide as it was left: everything revealed.
    setRevealed({
      id: next.id,
      step: delta < 0 ? slideFragmentSteps(next.geometry.html) : 0,
    });
    setCurrentId(next.id);
  };
  const forward = () => {
    if (step() < fragments()) setStep(step() + 1);
    else go(1);
  };
  const back = () => {
    if (step() > 0 && fragments() > 0)
      setStep(Math.min(step(), fragments()) - 1);
    else go(-1);
  };
  const handleKey = (key: string) => {
    if (key === 'Escape') props.onExit();
    else if (
      key === 'ArrowRight' ||
      key === 'ArrowDown' ||
      key === ' ' ||
      key === 'PageDown' ||
      key === 'Enter'
    )
      forward();
    else if (key === 'ArrowLeft' || key === 'ArrowUp' || key === 'PageUp')
      back();
    else return false;

    return true;
  };

  onMount(() => {
    const interaction = beginInteraction('canvas.artifact.present', {
      attributes: {
        'artifact.id': props.startId,
        'artifact.count': artifacts().length,
      },
    });
    root.focus();
    void root.requestFullscreen?.().catch(() => {});
    interaction.end();

    // Capture: no canvas or app shortcut, such as delete, acts behind the show.
    const onKeyDown = (event: KeyboardEvent) => {
      event.stopPropagation();
      // Enter and Space on a focused control press it, as anywhere else.
      const control =
        event.target instanceof Element &&
        event.target !== root &&
        event.target.closest('button, a[href], input, select, textarea');
      if (control && (event.key === 'Enter' || event.key === ' ')) return;
      if (handleKey(event.key)) event.preventDefault();
    };
    const onFullscreen = () => {
      // Leaving full screen with the browser's own Esc ends the show.
      if (!document.fullscreenElement) props.onExit();
    };
    window.addEventListener('keydown', onKeyDown, true);
    document.addEventListener('fullscreenchange', onFullscreen);
    onCleanup(() => {
      window.removeEventListener('keydown', onKeyDown, true);
      document.removeEventListener('fullscreenchange', onFullscreen);
      if (document.fullscreenElement === root)
        void document.exitFullscreen().catch(() => {});
    });
  });

  return (
    <Portal>
      <div
        ref={root}
        tabIndex={-1}
        role="dialog"
        aria-label="Artifact presentation"
        data-canvas-artifact-presentation
        class="fixed inset-0 z-modal flex flex-col bg-[black] outline-none"
      >
        <div class="relative min-h-0 flex-1 overflow-hidden">
          <Show when={current()?.id} keyed>
            {(id) => (
              <Show when={artifacts().find((item) => item.id === id)}>
                {(artifact) => (
                  <div
                    class="absolute inset-0"
                    ref={(element) =>
                      arrive(
                        element,
                        slideTransition(artifact().geometry.html),
                        direction
                      )
                    }
                  >
                    <ArtifactFrame
                      html={artifact().geometry.html}
                      title={artifact().geometry.title}
                      designWidth={artifact().geometry.designWidth}
                      designHeight={artifact().geometry.designHeight}
                      interactive
                      eager
                      step={step()}
                      onKey={handleKey}
                    />
                  </div>
                )}
              </Show>
            )}
          </Show>
        </div>
        <div class="flex shrink-0 items-center justify-center gap-2 p-2 text-[white] text-xs">
          <button
            type="button"
            aria-label="Previous artifact"
            class="rounded-full p-2 hover:bg-[white]/20 disabled:opacity-40"
            disabled={index() === 0 && step() === 0}
            onClick={back}
          >
            <CaretLeft class="size-4" />
          </button>
          <span
            class="tabular-nums"
            data-testid="canvas-artifact-presentation-counter"
          >
            {index() + 1} / {artifacts().length}
          </span>
          <button
            type="button"
            aria-label="Next artifact"
            class="rounded-full p-2 hover:bg-[white]/20 disabled:opacity-40"
            disabled={
              index() >= artifacts().length - 1 && step() >= fragments()
            }
            onClick={forward}
          >
            <CaretRight class="size-4" />
          </button>
          <span class="max-w-64 truncate px-2">
            {current()?.geometry.title}
          </span>
          <button
            type="button"
            aria-label="Exit presentation"
            class="rounded-full p-2 hover:bg-[white]/20"
            onClick={props.onExit}
          >
            <X class="size-4" />
          </button>
        </div>
      </div>
    </Portal>
  );
}
