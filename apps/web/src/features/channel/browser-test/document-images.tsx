// A message as an agent posts generated images: each file attached as a
// document. The real `Attachments` renders it; only the item preview, the
// signed-URL query and the chips' previews are stand-ins (see
// `document-images/`). `?docs=` lists the attached files, comma separated.
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import type { MessageData } from '@core/messages/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { render } from 'solid-js/web';
import { Attachments } from '../Message/Attachments';
import { MessageProvider } from '../Message/context';
import '@fontsource-variable/inter';
import '../../../index.css';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Dark');

const DOCUMENTS = (
  new URLSearchParams(location.search).get('docs') ?? 'mark.svg,mark-256.png'
).split(',');

const message: MessageData = {
  id: 'message-1',
  content: 'New mark, attached as an SVG and PNGs.',
  sender_id: 'bot|00000000-0000-0000-0000-000000000001',
  created_at: '2026-11-30T21:08:00Z',
  updated_at: '2026-11-30T21:08:00Z',
  attachments: DOCUMENTS.map((id, index) => ({
    id: `attachment-${index}`,
    entity_type: 'document',
    entity_id: id,
    created_at: '2026-11-30T21:08:00Z',
  })),
  reactions: [],
};

function Fixture() {
  return (
    <div class="p-4" style={{ width: 'min(100%, 900px)' }}>
      <MessageProvider value={() => message}>
        <Attachments />
      </MessageProvider>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
