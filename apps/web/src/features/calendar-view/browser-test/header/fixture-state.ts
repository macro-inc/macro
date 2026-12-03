import { createSignal } from 'solid-js';

const params = new URLSearchParams(location.search);
const [sidebarClosed, setSidebarClosed] = createSignal(
  params.get('sidebar') === 'closed'
);
const [searchEnabled, setSearchEnabled] = createSignal(
  params.get('search') !== 'off'
);

/** The page's setup: read from its URL, then changed by the test in place. */
export const HEADER_FIXTURE = {
  sidebarClosed,
  setSidebarClosed,
  searchEnabled,
  setSearchEnabled,
};
