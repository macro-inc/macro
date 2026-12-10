/**
 * The frame around the devtools tabs: where the window is, and which client
 * the tabs read.
 *
 * The "Toggle devtools" command imports this module, so it ships in the
 * startup bundle. Keep it free of JSX and imports from `components/`.
 */
import type { DevtoolsClient } from '@app/lib/devtools';
import { makePersistedState } from '@app/lib/persistence';
import {
  type Accessor,
  createContext,
  createSignal,
  useContext,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { z } from 'zod';

const WINDOW_STORAGE_KEY = 'macro:devtools:window';

const windowSchema = z.object({
  open: z.boolean(),
  minimized: z.boolean(),
  x: z.number(),
  y: z.number(),
  width: z.number(),
  height: z.number(),
  /** Where the user dragged the minimized pill. Unset until they drag it. */
  pill: z.object({ x: z.number(), y: z.number() }).optional(),
});

/** Whether the devtools window is open, and where the user left it. */
export const [devtoolsWindow, setDevtoolsWindow] = makePersistedState(
  createStore<z.infer<typeof windowSchema>>({
    open: false,
    minimized: false,
    x: 80,
    y: 80,
    width: 720,
    height: 420,
  }),
  {
    storages: {
      restore: () => {
        const stored = localStorage.getItem(WINDOW_STORAGE_KEY);
        if (stored === null) return undefined;
        const parsed = windowSchema.safeParse(JSON.parse(stored));
        return parsed.success ? parsed.data : undefined;
      },
      write: (value) =>
        localStorage.setItem(WINDOW_STORAGE_KEY, JSON.stringify(value)),
    },
  }
);

/**
 * Opens devtools from an entry point: the window on desktop, out of its pill
 * if it was minimized, or the sheet on a touch device.
 */
export function openDevtools() {
  setDevtoolsWindow({ open: true, minimized: false });
}

/** Which client the tabs read, and how a tab opens another one. */
export type DevtoolsShell = {
  client: Accessor<DevtoolsClient>;
  /** The page's own client, also while `client` is an opened one. */
  live: Accessor<DevtoolsClient>;
  /** The opened client's name, such as a capture file's. Undefined on the live client. */
  label: Accessor<string | undefined>;
  /** Shows `client` in place of the live one. The panel shows `label` in a banner. */
  setClient: (client: DevtoolsClient, label: string) => void;
  /** Goes back to the live client. */
  resetClient: () => void;
};

export const DevtoolsShellContext = createContext<DevtoolsShell>();

/**
 * A shell on `live`: the page's own client, a client for another tab, or a
 * test's fake. When `live` changes, the tabs start again on the new client.
 */
export function createDevtoolsShell(
  live: Accessor<DevtoolsClient>
): DevtoolsShell {
  const [opened, setOpened] = createSignal<{
    client: DevtoolsClient;
    label: string;
  }>();

  return {
    client: () => opened()?.client ?? live(),
    label: () => opened()?.label,
    setClient: (client, label) => setOpened({ client, label }),
    resetClient: () => setOpened(undefined),
    live,
  };
}

export function useDevtoolsShell(): DevtoolsShell {
  const shell = useContext(DevtoolsShellContext);
  if (!shell) throw new Error('useDevtoolsShell needs a DevtoolsShellContext');
  return shell;
}
