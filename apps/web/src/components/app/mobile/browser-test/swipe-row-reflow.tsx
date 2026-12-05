// Real swipe rows holding channel-message-shaped content, as a channel's touch
// timeline wraps each message (`MaybeSwipeToReplyRow`); no network.
import '@fontsource-variable/inter';
import '../../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { macroLightTheme } from '../../../../features/theme/themes/macro-light';
import { SwipableRow, SwipableRowProvider } from '../SwipableRow';

for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = 'true';
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const MESSAGES = [
  {
    id: 'short',
    author: 'Ada Owner',
    time: '8:10 AM',
    paragraphs: ['Plain message.'],
  },
  {
    id: 'long',
    author: 'Bartholomew Alexander Montgomery-Fitzwilliam',
    time: 'Yesterday at 11:47 PM',
    paragraphs: [
      'What now? I set up what I could, and now it is connected and so forth.',
      'I have a lot of notes elsewhere. I do not want to bring everything over, only what is useful to the team this quarter.',
      'I also have a board about the project, and a few lists I keep for myself.',
    ],
  },
  {
    id: 'medium',
    author: 'Cy Teammate',
    time: '11/6/26, 2:33 PM',
    paragraphs: [
      'Here is how to set things up cleanly without moving the clutter: import only the pages you use and leave the archive where it is.',
    ],
  },
];

declare global {
  interface Window {
    /** Folds a row away, as a list does before it drops a done row. */
    collapseRow?: (id: string) => Promise<void>;
    /** Unfolds a folded row, as a list does when it keeps the row after all. */
    expandRow?: (id: string) => void;
  }
}

function Fixture() {
  const [list, setList] = createSignal<HTMLElement>();
  const [collapse, setCollapse] = createSignal<(id: string) => Promise<void>>();
  const [expand, setExpand] = createSignal<(id: string) => void>();
  window.collapseRow = (id) => collapse()?.(id) ?? Promise.resolve();
  window.expandRow = (id) => expand()?.(id);

  return (
    <main
      ref={setList}
      class="h-dvh overflow-y-auto bg-panel px-2 text-ink"
      data-testid="timeline"
    >
      <SwipableRowProvider
        container={list}
        setCollapseEntity={setCollapse}
        setExpandEntity={setExpand}
      >
        <For each={MESSAGES}>
          {(message) => (
            <div class="flex flex-col w-full" data-testid={message.id}>
              <SwipableRow
                id={message.id}
                class="channel-message-swipe-to-reply-row"
                rowBgClass="bg-transparent"
              >
                <article
                  data-testid={`${message.id}-message`}
                  class="grid w-full grid-cols-[32px_1fr] gap-x-2 pt-2.5 pb-1"
                >
                  <div class="size-8 rounded-full bg-ink-extra-muted" />
                  <div class="flex min-w-0 flex-col gap-2">
                    <div class="flex flex-wrap items-baseline gap-x-1">
                      <span class="font-medium">{message.author}</span>
                      <time class="shrink-0 text-xs text-ink-extra-muted">
                        {message.time}
                      </time>
                    </div>
                    <For each={message.paragraphs}>
                      {(paragraph) => <p>{paragraph}</p>}
                    </For>
                  </div>
                </article>
              </SwipableRow>
            </div>
          )}
        </For>
      </SwipableRowProvider>
    </main>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
