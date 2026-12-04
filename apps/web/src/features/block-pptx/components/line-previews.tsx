/**
 * Small drawings of outline dash patterns and arrowheads, shown in the
 * Format pane's Dash type and arrow pickers in place of their names alone.
 */

import { match } from 'ts-pattern';

/** Dash and gap lengths, in multiples of the line width (as the engine's presets). */
const DASH_PATTERNS: Record<string, number[]> = {
  solid: [],
  dot: [1, 3],
  dash: [4, 3],
  lgDash: [8, 3],
  dashDot: [4, 3, 1, 3],
  lgDashDot: [8, 3, 1, 3],
  lgDashDotDot: [8, 3, 1, 3, 1, 3],
  sysDash: [3, 1],
  sysDot: [1, 1],
  sysDashDot: [3, 1, 1, 1],
  sysDashDotDot: [3, 1, 1, 1, 1, 1],
};

/** The outline dash presets, in PowerPoint's order. */
export const DASH_OPTIONS = [
  { value: 'solid', label: 'Solid' },
  { value: 'sysDot', label: 'Round dot' },
  { value: 'sysDash', label: 'Square dot' },
  { value: 'dash', label: 'Dash' },
  { value: 'dashDot', label: 'Dash dot' },
  { value: 'lgDash', label: 'Long dash' },
  { value: 'lgDashDot', label: 'Long dash dot' },
  { value: 'lgDashDotDot', label: 'Long dash dot dot' },
  // Presets PowerPoint reads but no longer offers.
  { value: 'dot', label: 'Dot' },
  { value: 'sysDashDot', label: 'Square dash dot' },
  { value: 'sysDashDotDot', label: 'Square dash dot dot' },
];

/** Arrowheads `setLine` takes. */
export const ARROW_OPTIONS = [
  { value: 'none', label: 'None' },
  { value: 'triangle', label: 'Arrow' },
  { value: 'arrow', label: 'Open arrow' },
  { value: 'stealth', label: 'Stealth arrow' },
  { value: 'diamond', label: 'Diamond' },
  { value: 'oval', label: 'Oval' },
];

const STROKE = 2;

/** A horizontal line drawn with a dash preset. */
export function DashPreview(props: { dash: string }) {
  // Round dots are zero-length dashes with round caps, as PowerPoint draws them.
  const pattern = () =>
    props.dash === 'sysDot'
      ? `0.01 ${2 * STROKE}`
      : (DASH_PATTERNS[props.dash] ?? []).map((n) => n * STROKE).join(' ');
  return (
    <svg viewBox="0 0 40 8" class="h-2 w-10" aria-hidden="true">
      <line
        x1="0"
        y1="4"
        x2="40"
        y2="4"
        stroke="currentColor"
        stroke-width={STROKE}
        stroke-dasharray={pattern() || undefined}
        stroke-linecap={props.dash === 'sysDot' ? 'round' : 'butt'}
      />
    </svg>
  );
}

/** A line ending in an arrowhead, at its start or its end. */
export function ArrowPreview(props: { head: string; at: 'start' | 'end' }) {
  const head = () =>
    match(props.head)
      .with('triangle', () => (
        <path d="M40 4 L32 0 L32 8 Z" fill="currentColor" />
      ))
      .with('stealth', () => (
        <path d="M40 4 L31 0 L34 4 L31 8 Z" fill="currentColor" />
      ))
      .with('arrow', () => (
        <path
          d="M32 0 L40 4 L32 8"
          fill="none"
          stroke="currentColor"
          stroke-width="1.5"
        />
      ))
      .with('diamond', () => (
        <path d="M40 4 L36 0 L32 4 L36 8 Z" fill="currentColor" />
      ))
      .with('oval', () => <circle cx="36" cy="4" r="3.5" fill="currentColor" />)
      .otherwise(() => null);
  return (
    <svg
      viewBox="0 0 40 8"
      class="h-2 w-10"
      aria-hidden="true"
      style={{ transform: props.at === 'start' ? 'scaleX(-1)' : undefined }}
    >
      <line
        x1="0"
        y1="4"
        x2={props.head === 'none' ? 40 : 34}
        y2="4"
        stroke="currentColor"
        stroke-width="1.5"
      />
      {head()}
    </svg>
  );
}
