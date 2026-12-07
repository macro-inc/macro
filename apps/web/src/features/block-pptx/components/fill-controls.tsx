/**
 * The fill choice and its settings (no fill, a solid color with
 * transparency, or a two-color gradient), shared by the Format pane and the
 * Format Background dialog.
 */

import type { FillKind } from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { Show } from 'solid-js';
import type { FillPatch } from '../core/fill';
import {
  PaneCheckbox,
  PaneChoice,
  PaneColor,
  type PaneColors,
  PaneNumber,
  PaneSlider,
} from './pane-controls';

type FillChoice = 'none' | 'solid' | 'gradient';

const FILL_CHOICES: readonly FillChoice[] = ['none', 'solid', 'gradient'];

function fillChoice(kind: FillKind | undefined): FillChoice | undefined {
  return FILL_CHOICES.find((choice) => choice === kind);
}

/**
 * No / solid / gradient fill, with its color, transparency or stops, as the
 * outline reports them, so undo and other people's edits show. Each edit
 * sends only the setting it changes; the caller merges it into each
 * target's own fill (`mergeFill`). A setting the selection does not share
 * shows blank.
 */
export function FillControls(props: {
  colors: PaneColors;
  kind: FillKind | undefined;
  /** `#RRGGBB` of the effective fill, if every target shares it. */
  color: string | undefined;
  /** Percent, if every target shares it. */
  transparency: number | undefined;
  /**
   * A gradient's first and last stop and angle, where every target shares
   * them; `linear` when every target's gradient is linear, the only kind
   * these controls can rewrite without changing its shape.
   */
  gradient: { linear: boolean; start?: string; end?: string; angle?: number };
  /** Applies one edit; edits sharing `group` (one slider drag) are one undo step. */
  apply: (patch: FillPatch | null, group?: string) => unknown;
  /** Lets commands wait for a transparency drag's queued values. */
  registerPending?: (flush: () => Promise<unknown>) => () => void;
  /** Offers "Follow the layout's background" (the slide background). */
  allowReset?: boolean;
  /** The slide shows its layout's background. */
  inherited?: boolean;
  disabled?: boolean;
}) {
  const send = async (patch: FillPatch | null, group?: string) => {
    await props.apply(patch, group);
  };
  const run = (patch: FillPatch | null) =>
    fireAndForget(send(patch), 'pptx-editor');
  return (
    <>
      <PaneChoice<FillChoice>
        label="Fill"
        value={fillChoice(props.kind)}
        disabled={props.disabled}
        options={[
          { value: 'none', label: 'No fill' },
          { value: 'solid', label: 'Solid' },
          { value: 'gradient', label: 'Gradient' },
        ]}
        onChange={(kind) => run({ kind })}
      />
      <Show when={props.kind === 'picture' || props.kind === 'pattern'}>
        <p class="text-ink-muted text-xs">
          {props.kind === 'picture' ? 'Picture fill' : 'Pattern fill'}
        </p>
      </Show>
      <Show when={props.allowReset}>
        <PaneCheckbox
          label="Follow the layout's background"
          checked={!!props.inherited}
          disabled={props.disabled || props.inherited}
          testId="pptx-background-reset"
          onChange={(checked) => {
            if (checked) run(null);
          }}
        />
      </Show>
      <Show when={props.kind === 'solid'}>
        <PaneColor
          label="Color"
          value={props.color}
          colors={props.colors}
          disabled={props.disabled}
          testId="pptx-pane-fill-color"
          onPick={(color) => run({ kind: 'solid', color })}
        />
        <PaneSlider
          label="Transparency"
          value={props.transparency}
          min={0}
          max={100}
          unit="%"
          disabled={props.disabled}
          testId="pptx-pane-fill-transparency"
          registerPending={props.registerPending}
          onApply={(v, group) =>
            send({ kind: 'solid', alpha: v > 0 ? 1 - v / 100 : null }, group)
          }
        />
      </Show>
      <Show when={props.kind === 'gradient' && !props.gradient.linear}>
        <p class="text-ink-muted text-xs">Radial gradient</p>
      </Show>
      <Show when={props.kind === 'gradient' && props.gradient.linear}>
        <PaneColor
          label="Start color"
          value={props.gradient.start}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(color) =>
            run({ kind: 'gradient', stop: { at: 'start', color } })
          }
        />
        <PaneColor
          label="End color"
          value={props.gradient.end}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(color) =>
            run({ kind: 'gradient', stop: { at: 'end', color } })
          }
        />
        <PaneNumber
          label="Angle"
          unit="°"
          value={props.gradient.angle}
          min={0}
          max={359}
          disabled={props.disabled}
          testId="pptx-pane-fill-angle"
          onCommit={(angle) => run({ kind: 'gradient', angle })}
        />
      </Show>
    </>
  );
}
