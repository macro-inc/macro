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

const message: MessageData = {
  id: 'fixture-message',
  content: '',
  sender_id: '',
  imported_author: { name: 'An author with a very long display name' },
  created_at: '2026-01-02T12:00:00Z',
  updated_at: '2026-01-02T12:00:00Z',
  attachments: [],
  reactions: [],
};

render(
  () => (
    <QueryClientProvider client={new QueryClient()}>
      <UserContextProvider>
        <main class="bg-page text-ink p-6">
          <div class="w-[280px] border border-edge p-2">
            <CollapseLongContentProvider value={true}>
              <ChannelMessage
                message={message}
                actions={{
                  onReact: () => {},
                  onCopyLink: () => {},
                  onCopyMessageText: () => {},
                  onEdit: () => {},
                  onDelete: () => {},
                }}
              />
            </CollapseLongContentProvider>
          </div>
        </main>
      </UserContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
