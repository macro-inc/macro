/**
 * Stage icon: a colored dot with a tint picked from a small palette by the
 * stage's position, so Macro's default stages keep their familiar colors.
 */

import { twMerge } from 'tailwind-merge';

const STAGE_TINT_PALETTE = [
  'text-ink-muted',
  'text-task',
  'text-note',
  'text-alert-ink',
  'text-accent',
  'text-success',
  'text-failure-ink',
] as const;

export function CrmStageIcon(props: { index: number; class?: string }) {
  return (
    <svg
      viewBox="0 0 12 12"
      class={twMerge(
        'size-3',
        props.class,
        STAGE_TINT_PALETTE[props.index % STAGE_TINT_PALETTE.length]
      )}
      aria-hidden="true"
    >
      <circle cx="6" cy="6" r="4" fill="currentColor" />
    </svg>
  );
}
