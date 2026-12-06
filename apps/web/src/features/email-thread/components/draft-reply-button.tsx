import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, cn, Spinner } from '@ui';
import { Show } from 'solid-js';
import type { EmailThreadDraftReply } from '../context/email-thread-view-context';

/**
 * Draft reply's button at the end of the thread's last message: at the right
 * of the Reply… bar on desktop, alone where the draft's card would be on
 * touch. A spinner and Writing a reply… while Macro writes.
 */
export function DraftReplyButton(props: {
  draftReply: EmailThreadDraftReply;
  class?: string;
}) {
  const writing = () => props.draftReply.writing();
  return (
    <Button
      variant="ghost"
      size="sm"
      class={cn('shrink-0', props.class)}
      disabled={writing() || props.draftReply.offline()}
      onClick={() => props.draftReply.draft()}
    >
      <Show
        when={writing()}
        fallback={<SparkleIcon class="size-4" aria-hidden="true" />}
      >
        <Spinner size="sm" decorative />
      </Show>
      {writing() ? t('emailThread.writingReply') : t('emailThread.draftReply')}
    </Button>
  );
}
