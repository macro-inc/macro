// From the agents view's New agent dialog (#12978, by Jacob).
import { cn } from '@ui';
import { For } from 'solid-js';
import {
  PORTRAIT_PALETTES,
  type PortraitColour,
} from '../../core/agent-portrait';

/** One round swatch per portrait colour; the picked one wears a ring. */
export function PortraitColourSwatches(props: {
  label: string;
  value: PortraitColour;
  /** The colour's name as people read it. */
  nameOf: (colour: PortraitColour) => string;
  disabled?: boolean;
  onChange: (colour: PortraitColour) => void;
}) {
  return (
    <div role="group" aria-label={props.label} class="flex items-center gap-2">
      <For each={PORTRAIT_PALETTES}>
        {(palette) => (
          <button
            type="button"
            aria-label={props.nameOf(palette.name)}
            aria-pressed={props.value === palette.name}
            disabled={props.disabled}
            data-portrait-colour={palette.name}
            // The picked swatch keeps a gap in the surface colour inside its ring.
            class={cn(
              'size-[18px] shrink-0 rounded-full outline-none focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-50',
              props.value === palette.name &&
                'shadow-[0_0_0_2px_var(--color-panel),0_0_0_4px_var(--color-ink)]'
            )}
            style={{
              background: `linear-gradient(45deg, ${palette.dark}, ${palette.mid}, ${palette.light})`,
            }}
            onClick={() => props.onChange(palette.name)}
          />
        )}
      </For>
    </div>
  );
}
