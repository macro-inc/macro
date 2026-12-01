// The handler map first: entering the chat tool modules through one of its
// renderers would evaluate that renderer before the module cycle resolves.
import '@core/component/AI/component/tool/handler';
import '@fontsource-variable/inter';
import '@fontsource-variable/roboto-mono';
import '../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { BlockOrchestrator } from '@core/orchestrator';
import type { NotificationSource } from '@notifications';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { UserMessageBubble } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import type { ToolUsePart } from '../../block-agent/component/parts/shared';
import { ToolCallPart } from '../../block-agent/component/parts/ToolCallPart';
import {
  GenerativeUiFlag,
  type ViewReplyHost,
  ViewReplyProvider,
} from '../context/generative-ui';
import type { View } from '../view';

/**
 * One entry of a views file: a view an agent presented, with the prompt and
 * model that produced it. `status: "running"` shows the call still in
 * flight.
 */
export type ViewEntry = {
  id: string;
  prompt?: string;
  model?: string;
  view: View;
  status?: 'running' | 'completed';
};

const params = new URLSearchParams(location.search);
const theme = params.get('theme');
if (theme) applyTheme(theme === 'dark' ? 'Macro Dark' : 'Macro Light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());
// The app clips the document to the window; this page scrolls, so a
// screenshot can take a view taller than the window.
document.documentElement.style.overflow = 'auto';
document.body.style.overflow = 'visible';
document.body.style.height = 'auto';
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');

// The test serves the file it was given at this address.
const entries: ViewEntry[] = await (await fetch('./genui-views.json')).json();

/** Stands in for a session: a pick is the next prompt, shown below. */
function fakeHost(): ViewReplyHost & { sent: () => string | undefined } {
  const [sent, setSent] = createSignal<string>();
  return {
    sent,
    canReply: () => true,
    answer: sent,
    send: async (text) => {
      setSent(text);
      return 'sent' as const;
    },
  };
}

function part(entry: ViewEntry): ToolUsePart {
  const running = entry.status === 'running';
  return {
    kind: 'tool_use',
    id: `view_${entry.id}`,
    name: { kind: 'mcp', server: 'macro_internal', tool: 'PresentView' },
    status: running ? 'running' : 'completed',
    detail: { kind: 'view', view: running ? null : entry.view, error: null },
  } as ToolUsePart;
}

function Entry(props: { entry: ViewEntry }) {
  const host = fakeHost();
  return (
    <article
      data-view-id={props.entry.id}
      class="macro-message-width mx-auto flex min-w-0 flex-col gap-4 px-4 py-5"
    >
      <Show when={props.entry.prompt}>
        <UserMessageBubble>{props.entry.prompt}</UserMessageBubble>
      </Show>
      <ViewReplyProvider host={host}>
        <ToolCallPart
          part={part(props.entry)}
          context={{
            sessionId: 'genui-fixture',
            messageId: `genui-fixture:${props.entry.id}`,
            partIndex: 0,
            inFlight: props.entry.status === 'running',
            followedBy: () => false,
          }}
        />
      </ViewReplyProvider>
      <Show when={host.sent()}>
        {(text) => (
          <div data-sent-reply>
            <UserMessageBubble>{text()}</UserMessageBubble>
          </div>
        )}
      </Show>
    </article>
  );
}

render(
  () => (
    // Entity widgets and item mentions read the workspace through queries as
    // the signed-in user; the test answers those reads (see the suite).
    <QueryClientProvider client={queryClient}>
      <GlobalAppStateProvider
        // List rows read who the viewer muted; nothing is muted here.
        notificationSource={
          { mutedEntities: () => [] } as unknown as NotificationSource
        }
        blockOrchestrator={{} as BlockOrchestrator}
      >
        <UserContextProvider>
          <GenerativeUiFlag enabled={params.get('flag') !== 'off'}>
            <main id="views" class="min-h-screen bg-panel text-ink">
              <For each={entries}>{(entry) => <Entry entry={entry} />}</For>
            </main>
          </GenerativeUiFlag>
        </UserContextProvider>
      </GlobalAppStateProvider>
    </QueryClientProvider>
  ),
  root
);
