import '@app/index.css';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { Transcript } from '../component/Transcript';
import { session, showTranscript } from './session';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const base: Pick<
  FoldedMessage,
  'agentSessionId' | 'requestId' | 'pending' | 'segments' | 'phase' | 'postedAt'
> = {
  agentSessionId: session.sessionId(),
  requestId: null,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
};

// A reply that presents the document it created as a card, between two
// paragraphs of text, as `execution.views.present` does.
const transcript: FoldedMessage[] = [
  {
    ...base,
    key: '0:user',
    turn: 0,
    author: { kind: 'user', userId: session.userId() },
    parts: [{ kind: 'text', text: 'Write a short version of the doc' }],
    stop: null,
  },
  {
    ...base,
    key: '0:agent',
    turn: 0,
    author: { kind: 'agent' },
    parts: [
      { kind: 'text', text: 'Let me draft a clean short version.' },
      {
        kind: 'tool_use',
        id: 'view_1',
        name: { kind: 'mcp', server: 'macro_internal', tool: 'PresentView' },
        status: 'completed',
        detail: {
          kind: 'view',
          view: {
            widgets: [
              {
                type: 'cards',
                title: 'Created',
                items: [{ type: 'document', id: 'document-1' }],
              },
            ],
          },
          error: null,
        },
      },
      { kind: 'text', text: 'I created the short version of the doc.' },
    ],
    stop: { kind: 'end_turn' },
  },
];

showTranscript(transcript, 'idle');

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
render(
  () => (
    <QueryClientProvider client={new QueryClient()}>
      <UserContextProvider>
        <StaticMarkdownContext>
          <main class="flex h-dvh flex-col bg-surface">
            <Transcript />
          </main>
        </StaticMarkdownContext>
      </UserContextProvider>
    </QueryClientProvider>
  ),
  root
);
