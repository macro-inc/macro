import { createContext, useContext } from 'solid-js';
import type { EntityData } from '../types/entity';

/**
 * The root a host names for a row filed in no folder (My Files, Shared with
 * me), where its name alone doesn't tell it from another listed row. Search
 * provides it; elsewhere a row at the root shows no location.
 */
const RootLocationContext =
  createContext<(entity: EntityData) => string | undefined>();

export const RootLocationProvider = RootLocationContext.Provider;

/** The host's root label for a row, or undefined outside such a host. */
export function useRootLocation() {
  return useContext(RootLocationContext);
}
