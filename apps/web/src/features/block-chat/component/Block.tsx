import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { t } from '@app/lib/i18n';
import { DEFAULT_CHAT_NAME } from '@block-chat/definition';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { SidePanel } from '@components/app/side-panel';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { NotificationReadMarker } from '@notifications';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { chatBlockData } from '../signal/chatBlockData';
import { Chat } from './Chat';
import { ChatSidePanelSections } from './sidepanel/ChatSidePanelSections';

export default function ChatBlock() {
  useBlockEntityCommands();
  const blockId = useBlockId();
  const notificationSource = useGlobalNotificationSource();
  const name = useBlockDocumentName(DEFAULT_CHAT_NAME);

  return (
    <DocumentBlockContainer
      loadingFallback={
        <Skeleton.List
          label={t('common.loading')}
          variant="message"
          count={4}
        />
      }
      title={name()}
    >
      <div class="size-full" tabIndex={-1}>
        <NotificationReadMarker
          notificationSource={notificationSource}
          entity={{ type: 'chat', id: blockId }}
        />
        <SidePanel.Layout defaultOpen={false} floating>
          <ChatSidePanelSections />
          <Show when={chatBlockData()}>{(data) => <Chat data={data()} />}</Show>
        </SidePanel.Layout>
      </div>
    </DocumentBlockContainer>
  );
}
