/**
 * Shared layout, collapse-level, and phone-sheet contexts for OfficeRibbon
 * controls.
 */

import type { ButtonTooltip } from '@ui/components/Button';
import { createContext, type JSX, Show, useContext } from 'solid-js';

/**
 * Whether the controls are in a phone sheet (`RibbonSheet`) rather than the
 * desktop ribbon: there each control is a tile, its icon over its caption,
 * 44px tall, and groups are sections of a wrapping grid.
 */
export const RibbonSheetContext = createContext(false);

/** Whether a control is drawn in a phone sheet rather than the ribbon. */
export const useInRibbonSheet = () => useContext(RibbonSheetContext);

/**
 * How the ribbon fits its open tab: each group registers itself, and while
 * the tab doesn't fit the ribbon steps groups down, rightmost first: large
 * buttons become small ones, then captions go, then the whole group folds
 * into one button (`createRibbonFit`). Controls outside a ribbon (panels,
 * dialogs) have no layout and never step down.
 */
export interface RibbonLayout {
  /** Gives the keyboard back to the text being edited, or else the document. */
  refocus: () => void;
  /**
   * Adds a group for as long as its owner lives; returns its id. `element`
   * places it: groups step down in their order on screen.
   */
  register: (label: string, element: () => HTMLElement | undefined) => string;
  /** How far a group has stepped down. */
  level: (id: string) => RibbonLevel;
}

/**
 * 0: as designed; 1: large buttons drawn small; 2: icons only; 3: the group
 * is one button that opens it.
 */
export type RibbonLevel = 0 | 1 | 2 | 3;

export const RibbonLayoutContext = createContext<RibbonLayout>();

/** How far the group around a control has stepped down. */
export const RibbonLevelContext = createContext<() => RibbonLevel>(
  (): RibbonLevel => 0
);

/**
 * A caption the ribbon hides once its group shows icons only; the control
 * keeps its icon, its accessible name, and gets its tooltip back
 * (`captionTooltip`).
 */
export function RibbonCaption(props: { children: JSX.Element }) {
  const level = useContext(RibbonLevelContext);
  return (
    <Show when={level() < 2}>
      <span>{props.children}</span>
    </Show>
  );
}

/**
 * A control's tooltip: none while its caption shows (it would only repeat
 * it); icon-only controls and hidden captions keep it. A disabled control
 * keeps it too, since there it says why.
 */
export function captionTooltip(
  tooltip: ButtonTooltip | undefined,
  captionShown: boolean,
  disabled: boolean | undefined
): ButtonTooltip | undefined {
  if (tooltip === undefined) return undefined;
  const options = typeof tooltip === 'string' ? { content: tooltip } : tooltip;
  return {
    ...options,
    disabled: (captionShown && !disabled) || options.disabled,
  };
}
