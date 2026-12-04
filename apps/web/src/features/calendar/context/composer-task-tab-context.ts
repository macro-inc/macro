import { type Accessor, createContext, useContext } from 'solid-js';

/** The composer's Task tab, offered only where a slot can be planned. */
export type ComposerTaskTab = {
  /** A new timed draft: the only kind a slot plans. */
  available: Accessor<boolean>;
  active: Accessor<boolean>;
  setActive: (active: boolean) => void;
};

export const ComposerTaskTabContext = createContext<ComposerTaskTab>();

export function useComposerTaskTab(): ComposerTaskTab | undefined {
  return useContext(ComposerTaskTabContext);
}
