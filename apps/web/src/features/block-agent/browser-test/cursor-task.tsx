import '@app/index.css';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type {
  FoldedMessage,
  MessagePart,
} from '@service-agent-fold/generated/types';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { Transcript } from '../component/Transcript';
import { session, showTranscript } from './session';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const message = (
  turn: number,
  author: { kind: 'user'; userId: string | null } | { kind: 'agent' },
  text: string
): FoldedMessage => ({
  agentSessionId: session.sessionId(),
  key: `${turn}:${author.kind}`,
  turn,
  author,
  parts: [{ kind: 'text', text } satisfies MessagePart],
  requestId: null,
  stop: author.kind === 'agent' ? { kind: 'end_turn' } : null,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
});

// The prompt Cursor writes when a subagent finishes, in the run it starts
// itself. Macro mirrors that run, so nobody sent it: the fold has no user.
const CURSOR_REPORT = [
  '<timestamp>Monday, Dec 7, 2026, 8:41 AM (UTC)</timestamp>',
  '<system_notification>',
  'The following task has finished. If you were already aware, ignore this notification and do not restate prior responses.',
  '',
  '<task>',
  'kind: subagent',
  'status: success',
  'task_id: bc-00000000-0000-4000-8000-000000000001',
  'title: Audit the change',
  'tool_call_id: call_1',
  'agent_id: bc-00000000-0000-4000-8000-000000000001',
  'detail: This is the last output of the subagent:',
  'No problems found in the changed files.',
  'Agent ID: bc-00000000-0000-4000-8000-000000000001 (can be used with the `resume` parameter to send a follow-up)',
  '</task>',
  '</system_notification>',
  '<user_query>Perform any necessary follow-up actions in response to the subagent completion above. If no follow-up work is needed, no further action is required.</user_query>',
].join('\n');

showTranscript(
  [
    message(
      1,
      { kind: 'user', userId: session.userId() },
      'Audit the change in the background'
    ),
    message(2, { kind: 'agent' }, 'Started a subagent to audit the change.'),
    message(3, { kind: 'user', userId: null }, CURSOR_REPORT),
    message(4, { kind: 'agent' }, 'The audit found nothing to change.'),
  ],
  'idle'
);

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
