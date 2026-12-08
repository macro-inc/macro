import '@app/index.css';
import { CollapseLongContentProvider } from '@channel/Message/context';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { UserContextProvider } from '@core/context/user';
import type { MessageData } from '@core/messages/types';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';

// Match app startup order so the message editor's circular imports initialize.
initializeLexical();
const { ChannelMessage } = await import('@channel/Message/ChannelMessage');

const fixtureMessage = (id: string, name: string): MessageData => ({
  id,
  content: '',
  sender_id: '',
  imported_author: { name },
  created_at: '2026-01-02T12:00:00Z',
  updated_at: '2026-01-02T12:00:00Z',
  attachments: [],
  reactions: [],
});

// The test reads which action ran from here.
const ran: string[] = [];
Object.assign(window, { ranMessageActions: ran });

// 280px is the narrowest margin card (docx); each card is a comment thread's
// first message.
const card = (message: MessageData) => (
  <div class="w-[280px] border border-edge p-2">
    <CollapseLongContentProvider value={true}>
      <ChannelMessage
        message={message}
        actions={{
          onReact: () => {},
          onReply: () => {
            ran.push(`reply:${message.id}`);
          },
          onCopyLink: () => {
            ran.push(`copy-link:${message.id}`);
          },
          onCopyMessageText: () => {
            ran.push(`copy-text:${message.id}`);
          },
          onEdit: () => {
            ran.push(`edit:${message.id}`);
          },
          onDelete: () => {
            ran.push(`delete:${message.id}`);
          },
        }}
      />
    </CollapseLongContentProvider>
  </div>
);

render(
  () => (
    <QueryClientProvider client={new QueryClient()}>
      <UserContextProvider>
        <main class="bg-page text-ink p-6 flex flex-col gap-6">
          {card(fixtureMessage('typical-name', 'Morgan Ellison'))}
          {card(
            fixtureMessage(
              'long-name',
              'An author with a very long display name'
            )
          )}
        </main>
      </UserContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
