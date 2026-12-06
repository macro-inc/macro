/**
 * Fill edits as the Format pane makes them: one setting at a time, applied
 * to each target's own effective fill so the settings the edit does not
 * touch (a translucent fill's transparency, a gradient's other stops and
 * angle, each shape's own color in a mixed selection) stay as they were.
 */

import type {
  BackgroundOutline,
  FillKind,
  FillSpec,
  GradientOutline,
} from '@core/pptx-engine/types';

/** A target's effective fill, as the outline reports it. */
export interface CurrentFill {
  kind?: FillKind;
  /** `#RRGGBB` of a solid fill (or a gradient's first stop). */
  color?: string;
  /** Opacity of a translucent solid fill. */
  alpha?: number;
  gradient?: GradientOutline;
}

/** One Format pane fill edit. */
export type FillPatch =
  | { kind: 'none' }
  | {
      kind: 'solid';
      color?: string;
      /** Opacity; `null` makes the fill opaque. */
      alpha?: number | null;
    }
  | {
      kind: 'gradient';
      /** The first (`start`) or last (`end`) stop's new color. */
      stop?: { at: 'start' | 'end'; color: string };
      angle?: number;
    };

const DEFAULT_COLOR = 'accent1';
const DEFAULT_END = 'bg1';
const DEFAULT_ANGLE = 90;

/** The fill `patch` makes of `current`, keeping every setting it does not set. */
export function mergeFill(patch: FillPatch, current: CurrentFill): FillSpec {
  if (patch.kind === 'none') return { kind: 'none' };
  if (patch.kind === 'solid') {
    const color = patch.color ?? current.color ?? DEFAULT_COLOR;
    const kept = current.kind === 'solid' ? current.alpha : undefined;
    const alpha = patch.alpha === undefined ? kept : patch.alpha;
    return alpha === null || alpha === undefined || alpha >= 1
      ? { kind: 'solid', color }
      : { kind: 'solid', color, alpha };
  }
  const colors =
    current.gradient && current.gradient.colors.length >= 2
      ? [...current.gradient.colors]
      : [current.color ?? DEFAULT_COLOR, DEFAULT_END];
  if (patch.stop) {
    colors[patch.stop.at === 'start' ? 0 : colors.length - 1] =
      patch.stop.color;
  }
  const angle = patch.angle ?? current.gradient?.angle ?? DEFAULT_ANGLE;
  return { kind: 'gradient', colors, angle };
}

/** Transparency in percent, as the pane shows it: 0 for an opaque fill. */
export function transparencyOf(alpha: number | undefined) {
  return alpha === undefined ? 0 : Math.round((1 - alpha) * 100);
}

/**
 * A slide background as `setBackground` takes it: `null` when the slide
 * follows its layout, `undefined` for a picture, pattern or radial gradient,
 * which a fill spec cannot express.
 */
export function backgroundFill(
  bg: BackgroundOutline
): FillSpec | null | undefined {
  if (!bg.own) return null;
  if (bg.kind === 'none') return { kind: 'none' };
  if (bg.kind === 'solid' && bg.color) return mergeFill({ kind: 'solid' }, bg);
  if (bg.kind === 'gradient' && bg.gradient?.angle !== undefined)
    return mergeFill({ kind: 'gradient' }, bg);
  return undefined;
}
