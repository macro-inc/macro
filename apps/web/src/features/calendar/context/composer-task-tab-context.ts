import { type Accessor, createContext, useContext } from 'solid-js';

/** The composer's Task tab, offered only where a slot can be planned. */
export type ComposerTaskTab = {
  /** A new timed draft: the only kind a slot plans. */
  available: Accessor<boolean>;
  active: Accessor<boolean>;
  /**
   * Swaps the popover's body. `byKeys` for a choice made from the keyboard:
   * the choices keep focus across the swap, so the next arrow key reaches the
   * next choice.
   */
  setActive: (active: boolean, byKeys?: boolean) => void;
  /** Whether the body that last mounted gives focus back to the choices. */
  choicesKeepFocus: () => boolean;
};

export const ComposerTaskTabContext = createContext<ComposerTaskTab>();

export function useComposerTaskTab(): ComposerTaskTab | undefined {
  return useContext(ComposerTaskTabContext);
}
