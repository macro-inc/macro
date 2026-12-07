import { ProgressPill, ProgressRing } from '@ui/components/ProgressPill';
import { Show } from 'solid-js';
import { PROGRESS_PILL_SPEC, PROGRESS_RING_SPEC } from '../core/specs/progress';
import { defineElement } from '../primitives/define-element';

export function defineProgressPill() {
  defineElement(PROGRESS_PILL_SPEC, ({ props }) => (
    <ProgressPill
      value={props.value ?? 0}
      max={props.max ?? 0}
      label={props.label ?? ''}
      size={props.size}
    />
  ));
}

export function defineProgressRing() {
  defineElement(PROGRESS_RING_SPEC, ({ props }) => {
    const fraction = () =>
      props.value === undefined ? null : Math.max(0, Math.min(1, props.value));
    const ring = () => <ProgressRing fraction={fraction()} size={props.size} />;
    // The ring is decorative; a label makes it a named progress bar.
    return (
      <Show when={props.label} fallback={ring()}>
        {(label) => (
          <span
            role="progressbar"
            aria-label={label()}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={
              fraction() === null
                ? undefined
                : Math.round((fraction() ?? 0) * 100)
            }
          >
            {ring()}
          </span>
        )}
      </Show>
    );
  });
}
