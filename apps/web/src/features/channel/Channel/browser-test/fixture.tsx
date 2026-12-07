import { createFindBarController } from '@core/component/createFindBarController';
import { FindBar } from '@core/component/FindBar';
import { registerPlainText } from '@lexical/plain-text';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import {
  createEffect,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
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
    /** The `?find` composer's text. */
    composerText: () => string;
    /** The `?find` messages find moved to, in order. */
    findNavigations: string[];
    /** Derives `?find`'s results again: a new list of the same matches. */
    deriveFindResultsAgain: () => void;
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

/**
 * `?find`: the find bar over a message list and an editor composer, opened
 * with Cmd+F or from a menu as the channel's is: the menu takes its item away,
 * opens the bar and gives its button the focus, and the field, an editor in
 * the channel, takes the focus a frame later. Its matches are the messages
 * holding the searched word, and moving to one scrolls it into view.
 */
function FindFixture() {
  let messageList: HTMLDivElement | undefined;
  const findMessages = messages.slice(0, 60);
  const [derivation, setDerivation] = createSignal(0);
  window.deriveFindResultsAgain = () => setDerivation((count) => count + 1);
  window.findNavigations = [];
  const findBar = createFindBarController<string>(
    ({ submittedQuery }) => ({
      results: () => {
        derivation();
        const words = submittedQuery();
        if (!words) return [];
        return findMessages
          .filter((message) => message.text.split(' ').includes(words))
          .map((message) => message.id);
      },
      isFetching: () => false,
      navigate: (id) => {
        window.findNavigations.push(id);
        document
          .querySelector(`[data-find-message="${id}"]`)
          ?.scrollIntoView({ block: 'center' });
      },
      key: (id) => id,
    }),
    { fallbackFocus: () => messageList?.focus({ preventScroll: true }) }
  );
  const editor = createEditor({
    namespace: 'composer',
    onError: (error) => {
      throw error;
    },
  });
  onCleanup(registerPlainText(editor));
  let composer: HTMLDivElement | undefined;
  onMount(() => {
    editor.setRootElement(composer ?? null);
    editor.update(() => {
      $getRoot().append(
        $createParagraphNode().append($createTextNode('hello world'))
      );
    });
  });
  window.composerText = () =>
    editor.getEditorState().read(() => $getRoot().getTextContent());
  const onKeyDown = (event: KeyboardEvent) => {
    if (!(event.metaKey || event.ctrlKey) || event.key !== 'f') return;
    event.preventDefault();
    findBar.open();
  };
  document.addEventListener('keydown', onKeyDown, true);
  onCleanup(() => document.removeEventListener('keydown', onKeyDown, true));
  createEffect(() => {
    if (!findBar.isOpen()) return;
    const frame = requestAnimationFrame(() =>
      document.querySelector<HTMLInputElement>('[data-find-bar] input')?.focus()
    );
    onCleanup(() => cancelAnimationFrame(frame));
  });
  let menuButton: HTMLButtonElement | undefined;
  const openFromMenu = () => {
    const item = document.createElement('button');
    document.body.append(item);
    item.focus();
    item.remove();
    findBar.open();
    menuButton?.focus();
  };

  return (
    <main style={{ font: '16px/24px sans-serif' }}>
      <div
        ref={messageList}
        data-message-list
        tabIndex={-1}
        style={{ height: '320px', 'overflow-y': 'auto' }}
      >
        <For each={findMessages}>
          {(message) => <p data-find-message={message.id}>{message.text}</p>}
        </For>
      </div>
      <Show when={findBar.isOpen()}>
        <FindBar controller={findBar} autofocus={false} />
      </Show>
      <div ref={composer} data-composer contentEditable />
      <button ref={menuButton} type="button" onClick={openFromMenu}>
        Find in channel
      </button>
    </main>
  );
}

const root = document.getElementById('root');
if (root) {
  const find = new URLSearchParams(location.search).has('find');
  render(() => (find ? <FindFixture /> : <Fixture />), root);
}
