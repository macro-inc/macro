import { createAnimationGroup } from '@app/lib/utils/create-animation-group';
import { cn } from '@ui';
import {
  createComputed,
  createEffect,
  type JSX,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { PrStatusIcon } from '../component/PrStatus';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { prLifecycleStatus } from '../primitives/pr-page-state';
import { PrMergeButton } from './shared/pr-details';
import { PR_STATUS_SLICE_STYLE, PrChecksStatusIcon } from './shared/pr-header';
import { PrTabs } from './shared/pr-tabs';

type StripCrossfade = {
  element: HTMLElement;
  outgoingOpacity: number;
  incomingOpacity: number;
};

/** Option C takes over the band tab row without remounting or resizing its controls. */
export function PrSlimBar(props: {
  page?: PrPageReadModel;
  scrolled: boolean;
  compact: boolean;
  changesVisible: boolean;
  onChecks: (trigger: HTMLButtonElement) => void;
  stack?: JSX.Element;
}) {
  const motion = createAnimationGroup();
  let host: HTMLDivElement | undefined;
  let surface: HTMLDivElement | undefined;
  let outgoing: HTMLElement | undefined;
  let pending: StripCrossfade | undefined;
  const mergeVisible = () => props.scrolled || props.changesVisible;
  const cancel = () => {
    motion.cancel();
    outgoing?.remove();
    outgoing = undefined;
  };

  // Preserve an inert visual of the old layout before Solid updates the real row.
  // The real Tabs stay mounted; only the two fixed layouts crossfade, never move.
  createComputed(
    on(
      () => props.scrolled,
      (_scrolled, previous) => {
        if (!surface || previous === undefined) return;
        if (
          typeof surface.animate !== 'function' ||
          window.matchMedia('(prefers-reduced-motion: reduce)').matches
        ) {
          cancel();
          pending = undefined;
          return;
        }
        const oldOpacity = Number.parseFloat(getComputedStyle(surface).opacity);
        const newOpacity = outgoing
          ? Number.parseFloat(getComputedStyle(outgoing).opacity)
          : 0;
        const snapshot = surface.cloneNode(true);
        if (!(snapshot instanceof HTMLElement)) return;
        snapshot.inert = true;
        snapshot.setAttribute('aria-hidden', 'true');
        snapshot.setAttribute('data-pr-strip-snapshot', '');
        snapshot.style.position = 'absolute';
        snapshot.style.inset = '0';
        snapshot.style.pointerEvents = 'none';
        // Cloned radio names and ids must never participate in the live Tabs.
        for (const element of snapshot.querySelectorAll('[id], [name]')) {
          element.removeAttribute('id');
          element.removeAttribute('name');
        }
        cancel();
        pending = {
          element: snapshot,
          outgoingOpacity: Number.isFinite(oldOpacity) ? oldOpacity : 1,
          incomingOpacity: Number.isFinite(newOpacity) ? newOpacity : 0,
        };
      }
    )
  );
  createEffect(
    on(
      () => props.scrolled,
      () => {
        if (!host || !surface || !pending) return;
        const snapshot = pending;
        pending = undefined;
        outgoing = snapshot.element;
        host.append(snapshot.element);
        motion.start(
          [
            {
              target: surface,
              keyframes: [
                { opacity: snapshot.incomingOpacity },
                { opacity: 1 },
              ],
            },
            {
              target: snapshot.element,
              keyframes: [
                { opacity: snapshot.outgoingOpacity },
                { opacity: 0 },
              ],
            },
          ],
          { duration: 150, easing: 'ease-out', fill: 'both' },
          () => {
            snapshot.element.remove();
            if (outgoing === snapshot.element) outgoing = undefined;
          }
        );
      }
    )
  );
  onCleanup(cancel);

  return (
    <div ref={host} class="relative h-12">
      <div
        ref={surface}
        class={cn(
          'relative box-border h-12',
          props.scrolled && 'border-b border-edge-frame bg-panel'
        )}
        style={props.scrolled ? PR_STATUS_SLICE_STYLE : undefined}
      >
        <div
          class={cn(
            'relative mx-auto h-full w-full px-6 @max-[719px]/pr-page:px-4 @min-[1441px]/pr-page:max-w-[1376px]',
            props.scrolled && '@max-[599px]/pr-page:px-2'
          )}
        >
          <div class="relative flex h-full items-center">
            <div
              class="absolute inset-y-0 left-0 flex items-center"
              style={{ opacity: props.scrolled ? 1 : 0 }}
              inert={!props.scrolled}
              aria-hidden={!props.scrolled}
            >
              <Show when={props.page}>
                {(page) => (
                  <div class="flex shrink-0 items-center gap-2.5">
                    <span class="flex w-6 shrink-0 justify-center">
                      <PrStatusIcon
                        status={prLifecycleStatus(page().pullRequest)}
                        class="size-5"
                      />
                    </span>
                    <div class="flex items-center gap-2 @max-[599px]/pr-page:gap-1">
                      <span class="font-mono text-xs text-ink-subtle">
                        #{page().prRef.number}
                      </span>
                      <PrChecksStatusIcon
                        page={page()}
                        size="strip"
                        onClick={props.onChecks}
                      />
                      {props.stack}
                    </div>
                  </div>
                )}
              </Show>
            </div>
            <div
              class={cn(
                'flex w-full items-center gap-2 @max-[599px]/pr-page:gap-1',
                props.scrolled
                  ? 'justify-end'
                  : '@min-[720px]/pr-page:pl-[34px]'
              )}
            >
              <div class="shrink-0">
                <PrTabs compact={props.scrolled && props.compact} />
              </div>
              <Show when={!props.scrolled}>
                <span class="flex-1" />
              </Show>
              <div
                class="shrink-0"
                style={{ opacity: mergeVisible() ? 1 : 0 }}
                inert={!mergeVisible()}
                aria-hidden={!mergeVisible()}
              >
                <Show when={props.page}>
                  {(page) => <PrMergeButton page={page()} />}
                </Show>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
