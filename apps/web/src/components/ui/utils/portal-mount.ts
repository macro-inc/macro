import { createContext, useContext } from 'solid-js';

/**
 * Where menus, tooltips and dialogs portal to when a host names a place. The
 * app names none, so they mount on `<body>`; artifact pages give the root
 * their component styles apply under.
 */
export const PortalMountContext = createContext<HTMLElement>();

export function usePortalMount() {
  return useContext(PortalMountContext);
}
