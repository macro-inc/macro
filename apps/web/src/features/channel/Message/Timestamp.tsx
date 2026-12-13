import { cn } from '@ui';
import { MessageTime } from '../components/MessageTime';
import { useCollapseLongContent, useMessage } from './context';

type TimestampProps = {
  class?: string;
};

export function Timestamp(props: TimestampProps) {
  const message = useMessage();
  // A document comment card is too narrow for a full date beside its actions.
  const compact = useCollapseLongContent();

  return (
    <MessageTime
      at={message().created_at}
      compact={compact}
      class={cn('tabular-nums', props.class)}
    />
  );
}
