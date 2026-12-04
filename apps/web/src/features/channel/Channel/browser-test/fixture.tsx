import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  ThreadList,
  type ThreadListInitialPosition,
  type ThreadListScrollSnapshot,
  type ThreadListScrollState,
} from '../ThreadList';

const WORDS =
  'the agent read the channel history and opened a pull request with the fix while the team kept talking about the release'.split(
    ' '
  );

// Messages of varied length, so rows rewrap when the pane narrows.
const messages = Array.from({ length: 200 }, (_, index) => ({
  id: `message-${index}`,
  text: Array.from(
    { length: 6 + ((index * 37) % 90) },
    (_, word) => WORDS[(index + word) % WORDS.length]
  ).join(' '),
}));
const text = new Map(messages.map((message) => [message.id, message.text]));
const allKeys = messages.map((message) => message.id);

declare global {
  interface Window {
    setPaneWidth: (width: string) => void;
    /**
     * Reopens the channel from its last scroll snapshot, at the pane's width,
     * optionally with only messages `first` to `last` loaded (a window
     * loaded around another message than the one the snapshot was taken in).
     */
    reopenChannel: (window?: { first: number; last: number }) => void;
    /** How many scroll states the list has published. */
    publishes: number;
  }
}

/** The production channel list in a pane whose width the test controls. */
function Fixture() {
  const [width, setWidth] = createSignal('100%');
  window.setPaneWidth = setWidth;
  const [open, setOpen] = createSignal(true);
  const [keys, setKeys] = createSignal(allKeys);
  let snapshot: ThreadListScrollSnapshot | undefined;
  let initialPosition: ThreadListInitialPosition = { type: 'latest' };
  // `?insetsFromScroll`: like a channel whose insets read what the list last
  // published, the insets are a new, equal object after every publish.
  const insetsFromScroll = new URLSearchParams(location.search).has(
    'insetsFromScroll'
  );
  const [published, setPublished] = createSignal<ThreadListScrollState>();
  window.publishes = 0;
  window.reopenChannel = (window) => {
    setOpen(false);
    if (snapshot) initialPosition = { type: 'restore', snapshot };
    setKeys(window ? allKeys.slice(window.first, window.last + 1) : allKeys);
    setOpen(true);
  };

  return (
    <main style={{ height: '100vh', margin: 0, font: '16px/24px sans-serif' }}>
      <div
        data-pane
        style={{ position: 'relative', height: '100%', width: width() }}
      >
        <Show when={open()}>
          <ThreadList
            keys={keys}
            initialPosition={initialPosition}
            insets={
              insetsFromScroll
                ? { start: 0, end: published() ? 0 : 0 }
                : undefined
            }
            onScroll={(state, next) => {
              window.publishes += 1;
              setPublished(state);
              snapshot = next ?? snapshot;
            }}
          >
            {(item) => (
              <div data-message={item.id} style={{ padding: '8px 0' }}>
                <strong>{item.id}</strong> {text.get(item.id)}
              </div>
            )}
          </ThreadList>
        </Show>
      </div>
    </main>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
