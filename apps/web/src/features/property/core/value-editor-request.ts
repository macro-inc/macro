import {
  type Accessor,
  createContext,
  createSignal,
  onCleanup,
  useContext,
} from 'solid-js';

/** How long an added property's chip has to appear and claim its editor. */
const REQUEST_TTL_MS = 15_000;

/**
 * Asks the chip of a property just added to open its value editor once it
 * shows. Adding returns before the chip exists (the assignment and pin land
 * later), so the request waits for the first matching `<Property.Root>` under
 * the same provider to claim it.
 */
export type ValueEditorRequests = {
  /** The definition whose chip should open its editor, if any. */
  pending: Accessor<string | undefined>;
  request: (definitionId: string) => void;
  /** True once, for the first root that matches the pending request. */
  claim: (definitionId: string) => boolean;
  cancel: () => void;
};

export const ValueEditorRequestContext = createContext<ValueEditorRequests>();

export function useValueEditorRequests(): ValueEditorRequests | undefined {
  return useContext(ValueEditorRequestContext);
}

export function createValueEditorRequests(): ValueEditorRequests {
  const [pending, setPending] = createSignal<string>();
  let expiry: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => {
    if (expiry) clearTimeout(expiry);
    expiry = undefined;
    setPending(undefined);
  };
  onCleanup(cancel);

  return {
    pending,
    request: (definitionId) => {
      cancel();
      setPending(definitionId);
      expiry = setTimeout(cancel, REQUEST_TTL_MS);
    },
    claim: (definitionId) => {
      if (pending() !== definitionId) return false;
      cancel();
      return true;
    },
    cancel,
  };
}
