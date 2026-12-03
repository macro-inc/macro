import { type Accessor, createContext, useContext } from 'solid-js';

const TRACKED = () => false;
const UntrackedEntitiesContext = createContext<Accessor<boolean>>(TRACKED);

/**
 * While `value` reads true, views under it show an entity without tracking it.
 * Tracking tells the gateway the reader has the entity open: they join its
 * live viewers, and it counts as an open among their recents. A surface that
 * shows entities before the reader opened them (a card of the Notifications
 * feed) holds that back, and gets no live updates in exchange: it reads again
 * itself when it learns of news. Once `value` reads false (the reader opened
 * it), the views track as anywhere else.
 */
export const UntrackedEntitiesProvider = UntrackedEntitiesContext.Provider;

/** Whether the view is shown before the reader opened it; see `UntrackedEntitiesProvider`. */
export function useEntitiesUntracked(): Accessor<boolean> {
  return useContext(UntrackedEntitiesContext);
}
