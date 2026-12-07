import type { ConnectAppSurface } from '@macro-inc/lexical-core';
import { createContext } from 'solid-js';

/** An agent session may handle connection in place and resume its own pending request. */
export const AppConnectionContext = createContext<{
  /** `surface: 'import'` connects what the app's importer reads. */
  connect: (app: {
    appSlug: string;
    name: string;
    surface?: ConnectAppSurface;
  }) => Promise<void>;
  disabled: () => boolean;
}>();
