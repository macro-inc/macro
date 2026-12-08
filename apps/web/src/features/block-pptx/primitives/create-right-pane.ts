/**
 * The one pane docked right of the slide. Format, Animation, Selection,
 * Comments and Spelling share the slot: opening one replaces whichever was
 * open, and closing one leaves the slot empty, as in Google Slides and
 * Sheets.
 */

import { createSignal } from 'solid-js';
import type { PaneSection } from '../core/panes';

/** What the right-side slot shows. */
export type RightPane =
  | { kind: 'format'; section: PaneSection }
  | { kind: 'animations' }
  | { kind: 'selection' }
  | { kind: 'comments' }
  | { kind: 'spelling' };

export type RightPaneKind = RightPane['kind'];

/** A pane's open state as a pane primitive takes it. */
export interface PaneSlotState {
  open: () => boolean;
  setOpen: (open: boolean) => void;
}

export function createRightPane() {
  const [pane, setPane] = createSignal<RightPane | null>(null);
  const is = (kind: RightPaneKind) => pane()?.kind === kind;
  const show = (next: RightPane) => setPane(next);
  /** Closes `kind` if it is the open pane (any pane when omitted). */
  const close = (kind?: RightPaneKind) => {
    if (kind === undefined || is(kind)) setPane(null);
  };
  /** One pane's open state, for the primitives that own a pane's content. */
  const slot = (kind: Exclude<RightPaneKind, 'format'>): PaneSlotState => ({
    open: () => is(kind),
    setOpen: (open) => (open ? show({ kind }) : close(kind)),
  });
  return {
    pane,
    is,
    show,
    close,
    slot,
    /** The open Format pane's section. */
    format: () => {
      const p = pane();
      return p?.kind === 'format' ? p.section : null;
    },
    toggle: (kind: Exclude<RightPaneKind, 'format'>) =>
      is(kind) ? close(kind) : show({ kind }),
  };
}

export type RightPaneState = ReturnType<typeof createRightPane>;
