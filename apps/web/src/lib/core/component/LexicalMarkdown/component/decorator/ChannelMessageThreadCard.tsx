import { navigateToChannelMessage } from '@block-channel/utils/link';
import { ReadonlyThread } from '@channel/StandaloneThread';
import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
import { fireAndForget } from '@core/util/fireAndForget';

type ChannelMessageThreadCardProps = {
  channelId: string;
  messageId: string;
};

export function ChannelMessageThreadCard(props: ChannelMessageThreadCardProps) {
  const orchestrator = useGlobalBlockOrchestrator();

  const openMessage = (clickedMessageId: string, e: MouseEvent) => {
    e.stopPropagation();
    const isReply = clickedMessageId !== props.messageId;
    fireAndForget(
      navigateToChannelMessage(
        orchestrator,
        props.channelId,
        clickedMessageId,
        isReply ? props.messageId : undefined
      ),
      'channel-message-thread-card'
    );
  };

  return (
    <ReadonlyThread
      channelId={props.channelId}
      messageId={props.messageId}
      onClickMessage={openMessage}
      onOpenMessage={openMessage}
    />
  );
}
