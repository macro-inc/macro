import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignJustify from '@icon/system/regular/text-align-justify.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import { Button } from '@ui';
import { For } from 'solid-js';
import { Dynamic } from 'solid-js/web';

/** Left, centre and right, for text that cannot be justified. */
export const FLUSH_ALIGNMENTS = [
  { value: 'left', label: 'Left', icon: AlignLeft },
  { value: 'center', label: 'Center', icon: AlignCenter },
  { value: 'right', label: 'Right', icon: AlignRight },
] as const;

/** The ways a block of text can be aligned, in the order they are offered. */
export const TEXT_ALIGNMENTS = [
  ...FLUSH_ALIGNMENTS,
  { value: 'justify', label: 'Justify', icon: AlignJustify },
] as const;

type Alignment = (typeof TEXT_ALIGNMENTS)[number];

/**
 * An inspector's row of text-alignment buttons, the current one pressed. Each
 * is named `Align <prefix><alignment>`, so a panel that also aligns objects
 * can tell its text buttons apart with `prefix="text "`.
 */
export function TextAlignGroup<Choice extends Alignment>(props: {
  alignments: readonly Choice[];
  value: string | undefined;
  onChange: (align: Choice['value']) => void;
  prefix?: string;
}) {
  return (
    <div class="flex gap-1" role="group" aria-label="Text align">
      <For each={props.alignments}>
        {(alignment) => (
          <Button
            variant={props.value === alignment.value ? 'primary' : 'ghost'}
            size="icon-xs"
            aria-label={`Align ${props.prefix ?? ''}${alignment.label.toLowerCase()}`}
            aria-pressed={props.value === alignment.value}
            tooltip={alignment.label}
            onClick={() => props.onChange(alignment.value)}
          >
            <Dynamic component={alignment.icon} class="size-3.5" />
          </Button>
        )}
      </For>
    </div>
  );
}
