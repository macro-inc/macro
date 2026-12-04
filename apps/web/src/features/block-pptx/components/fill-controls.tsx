/**
 * The fill choice and its settings (no fill, a solid color with
 * transparency, or a two-color gradient), shared by the Format pane and the
 * Format Background dialog.
 */

import type { FillKind, FillSpec } from '@core/pptx-engine/types';
import { createSignal, Show } from 'solid-js';
import {
  PaneCheckbox,
  PaneChoice,
  PaneColor,
  type PaneColors,
  PaneNumber,
  PaneSlider,
} from './pane-controls';

type FillChoice = 'none' | 'solid' | 'gradient';

function fillChoice(kind: FillKind | undefined): FillChoice | undefined {
  if (kind === 'none' || kind === 'solid' || kind === 'gradient') return kind;
  return undefined;
}

/**
 * No / solid / gradient fill, with its color, transparency or stops. The
 * choice and the color follow the outline, so undo and other people's edits
 * show; transparency and the gradient's end color, which the outline does
 * not report, start from what was last set here.
 */
export function FillControls(props: {
  colors: PaneColors;
  kind: FillKind | undefined;
  /** `#RRGGBB` of the effective fill. */
  color: string | undefined;
  apply: (fill: FillSpec | null) => void;
  /** Offers "Follow the layout's background" (the slide background). */
  allowReset?: boolean;
  /** The slide shows its layout's background. */
  inherited?: boolean;
  disabled?: boolean;
}) {
  const color = () => props.color ?? 'accent1';
  const [transparency, setTransparency] = createSignal(0);
  const [end, setEnd] = createSignal('bg1');
  const [angle, setAngle] = createSignal(90);
  const solid = (value = color()) =>
    props.apply({
      kind: 'solid',
      color: value,
      ...(transparency() > 0 ? { alpha: 1 - transparency() / 100 } : {}),
    });
  const gradient = (start = color()) =>
    props.apply({ kind: 'gradient', colors: [start, end()], angle: angle() });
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
        onChange={(k) => {
          if (k === 'none') props.apply({ kind: 'none' });
          else if (k === 'solid') solid();
          else gradient();
        }}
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
            if (checked) props.apply(null);
          }}
        />
      </Show>
      <Show when={props.kind === 'solid'}>
        <PaneColor
          label="Color"
          value={color()}
          colors={props.colors}
          disabled={props.disabled}
          testId="pptx-pane-fill-color"
          onPick={(v) => solid(v)}
        />
        <PaneSlider
          label="Transparency"
          value={transparency()}
          min={0}
          max={100}
          unit="%"
          onRelease
          disabled={props.disabled}
          testId="pptx-pane-fill-transparency"
          onApply={(v) => {
            setTransparency(v);
            solid();
          }}
        />
      </Show>
      <Show when={props.kind === 'gradient'}>
        <PaneColor
          label="Start color"
          value={color()}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(v) => gradient(v)}
        />
        <PaneColor
          label="End color"
          value={end()}
          colors={props.colors}
          disabled={props.disabled}
          onPick={(v) => {
            setEnd(v);
            gradient();
          }}
        />
        <PaneNumber
          label="Angle"
          unit="°"
          value={angle()}
          min={0}
          max={359}
          disabled={props.disabled}
          onCommit={(v) => {
            setAngle(v);
            gradient();
          }}
        />
      </Show>
    </>
  );
}
