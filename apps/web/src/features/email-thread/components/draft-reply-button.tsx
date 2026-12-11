import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, cn } from '@ui';
import { Show } from 'solid-js';
import type { EmailThreadDraftReply } from '../context/email-thread-view-context';
import { DraftReplyInput } from './draft-reply-input';

/** Opens the inline instruction row at the end of a thread. */
export function DraftReplyButton(props: {
  draftReply: EmailThreadDraftReply;
  class?: string;
}) {
  let button: HTMLButtonElement | undefined;
  const active = () =>
    props.draftReply.state().phase !== 'closed' || props.draftReply.writing();
  const instruction = () => {
    const state = props.draftReply.state();
    return state.phase === 'closed' ? '' : state.instruction;
  };
  return (
    <Show
      when={active()}
      fallback={
        <Button
          ref={button}
          variant="ghost"
          size="sm"
          class={cn('shrink-0', props.class)}
          disabled={props.draftReply.offline()}
          onClick={() => props.draftReply.draft()}
        >
          <SparkleIcon class="size-4" aria-hidden="true" />
          {t('emailThread.draftReply')}
        </Button>
      }
    >
      <div class="min-w-0 w-full">
        <DraftReplyInput
          placeholder={t('emailThread.draftInstruction')}
          submitLabel={t('emailThread.draftReply')}
          writingLabel={t('emailThread.writingReply')}
          instruction={instruction()}
          writing={props.draftReply.writing()}
          error={
            props.draftReply.state().phase === 'error'
              ? t('emailThread.draftReplyFailed')
              : undefined
          }
          disabled={props.draftReply.offline()}
          onSubmit={props.draftReply.submit}
          onCancel={() => {
            props.draftReply.cancel();
            queueMicrotask(() => button?.focus());
          }}
        />
      </div>
    </Show>
  );
}
