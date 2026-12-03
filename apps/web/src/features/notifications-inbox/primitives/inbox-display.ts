import { type Accessor, createSignal } from 'solid-js';

/**
 * Whether the reader sees notifications as one-line Condensed rows, kept in
 * `storage` between visits.
 */
export function createCondensedPreference(storage: {
  read: () => string | null;
  write: (value: string) => void;
}): {
  condensed: Accessor<boolean>;
  setCondensed: (condensed: boolean) => void;
} {
  const [condensed, setCondensed] = createSignal(storage.read() === 'true');
  return {
    condensed,
    setCondensed: (next) => {
      setCondensed(next);
      storage.write(String(next));
    },
  };
}

/** How desktop Notifications lays out its rows. */
export type InboxLayout = 'list' | 'feed';

/**
 * Whether the reader sees the list beside its preview or the feed of cards,
 * kept in `storage` between visits. Anything unreadable is the list.
 */
export function createLayoutPreference(storage: {
  read: () => string | null;
  write: (value: string) => void;
}): {
  layout: Accessor<InboxLayout>;
  setLayout: (layout: InboxLayout) => void;
} {
  const [layout, setLayout] = createSignal<InboxLayout>(
    storage.read() === 'feed' ? 'feed' : 'list'
  );
  return {
    layout,
    setLayout: (next) => {
      setLayout(next);
      storage.write(next);
    },
  };
}
