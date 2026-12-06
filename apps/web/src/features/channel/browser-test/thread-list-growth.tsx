// A channel short enough to sit at the bottom of its pane: one thread, its
// root and two replies, in the real list. Each message is the real message
// root, whose toolbar mounts only while the pointer or focus is on it, as
// the channel's own does. `window.grow` then puts a block above the root
// inside the same row, as a channel's "created" line does when the channel
// arrives after its messages.
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import type { MessageData } from '@core/messages/types';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { ThreadList } from '../Channel/ThreadList';
import { useMessageActionMenuVisibility } from '../Message/context';
import { Root } from '../Message/Root';
import '@fontsource-variable/inter';
import '../../../index.css';

applyTheme('Macro Dark');

declare global {
  interface Window {
    grow: (height: number) => void;
    reacted: string[];
  }
}

const MESSAGES = [
  { id: 'root', text: 'thread start' },
  { id: 'first', text: 'first reply' },
  { id: 'good', text: 'the good reply' },
];

function message(id: string, content: string): MessageData {
  return {
    id,
    content,
    sender_id: 'macro|sender@example.com',
    created_at: '2026-12-06T06:31:00Z',
    updated_at: '2026-12-06T06:31:00Z',
    attachments: [],
    reactions: [],
  };
}

function Toolbar(props: { id: string }) {
  const visibility = useMessageActionMenuVisibility();
  return (
    <Show when={visibility.visible()}>
      <div
        class="absolute right-4 bottom-full z-10 rounded border border-edge bg-panel"
        data-message-hover-actions
      >
        <button
          type="button"
          aria-label="React ❤️"
          class="px-2"
          onClick={() => window.reacted.push(props.id)}
        >
          ❤️
        </button>
      </div>
    </Show>
  );
}

function Fixture() {
  const [growth, setGrowth] = createSignal(0);
  window.grow = setGrowth;
  window.reacted = [];
  return (
    <div style={{ height: '600px', width: '720px' }}>
      <ThreadList
        keys={() => ['thread']}
        initialPosition={{ type: 'latest' }}
        followOnAppend
      >
        {() => (
          <div data-channel-thread-row class="w-full">
            <Show when={growth() > 0}>
              <div
                class="px-3 pt-4"
                style={{ height: `${growth()}px` }}
                data-created-line
              >
                Channel created
              </div>
            </Show>
            <For each={MESSAGES}>
              {(item) => (
                <Root
                  message={message(item.id, item.text)}
                  class="px-3 py-2 hover:bg-hover"
                >
                  <Toolbar id={item.id} />
                  <p>{item.text}</p>
                </Root>
              )}
            </For>
          </div>
        )}
      </ThreadList>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
