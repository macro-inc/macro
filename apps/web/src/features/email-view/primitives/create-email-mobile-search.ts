import { type Accessor, createEffect, createSignal, on } from 'solid-js';

/**
 * Whether Email's phone search page is open. Closing it ends its search, so
 * no query stays applied to the list without a field to clear it. Back and
 * Escape close it too, but keep what was typed for the next opening, which
 * shows it again selected.
 */
export function createEmailMobileSearch(options: {
  /** The flag is on and the current tab can be searched. */
  available: Accessor<boolean>;
  search: Accessor<string>;
  setSearch: (search: string) => void;
}) {
  // A view restored with a search opens on its results.
  const [open, setOpen] = createSignal(options.search().trim() !== '');
  const searching = () => options.available() && open();
  // Typed before Back or Escape closed the page; the next opening shows it.
  let kept = '';
  const [restored, setRestored] = createSignal(false);

  // The view also calls this on a tab change. With the page already left,
  // what Back kept waits for the next opening.
  const close = () => {
    if (open()) {
      kept = '';
      setRestored(false);
    }
    options.setSearch('');
    setOpen(false);
  };
  const leave = () => {
    const search = options.search();
    close();
    if (search.trim()) kept = search;
  };
  const reopen = () => {
    setRestored(kept !== '');
    if (kept) options.setSearch(kept);
    kept = '';
    setOpen(true);
  };

  // The page can also go away without Cancel (the flag turns off, the tab
  // changes to one that cannot search); its search ends with it.
  createEffect(
    on(
      searching,
      (now, before) => {
        if (before && !now && open()) close();
      },
      { defer: true }
    )
  );

  return { searching, open: reopen, close, leave, restored };
}
