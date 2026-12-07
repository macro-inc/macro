import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import OpenIcon from '@icon/system/regular/arrow-square-out.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import { CopyButton, cn, Toolbar } from '@ui';
import { Show } from 'solid-js';
import { useMessage } from './context';

type PinnedActionsProps = {
  /** Link to this message in its channel. */
  link: string;
  onOpen: (event: MouseEvent) => void;
  class?: string;
};

async function copyText(text: string, failure: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch (error) {
    console.error('failed to copy message', error);
    toast.failure(failure);
    return false;
  }
}

/**
 * Always-visible actions for a message shown outside its channel (a message
 * embedded in an AI chat or document), where hover-only actions are easy to
 * miss: open it in the channel, copy its text, copy its link.
 */
export function PinnedActions(props: PinnedActionsProps) {
  const message = useMessage();

  return (
    <div
      class={cn('absolute top-1 right-2 z-10', props.class)}
      data-message-pinned-actions
    >
      <Toolbar size="icon-sm" onClick={(event) => event.stopPropagation()}>
        <Toolbar.Button
          aria-label={t('messageActions.openInChannel')}
          tooltip={t('messageActions.openInChannel')}
          data-message-action="open"
          onClick={(event) => props.onOpen(event)}
        >
          <OpenIcon class="size-4" />
        </Toolbar.Button>
        <Show when={message().content}>
          {(content) => (
            <CopyButton
              as={Toolbar.Button}
              icon={<CopyIcon class="size-4" />}
              aria-label={t('messageActions.copyText')}
              tooltip={t('messageActions.copyText')}
              data-message-action="copy-message-text"
              onClick={() =>
                copyText(content(), t('messageActions.copyTextFailed'))
              }
            />
          )}
        </Show>
        <CopyButton
          as={Toolbar.Button}
          icon={<LinkIcon class="size-4" />}
          aria-label={t('messageActions.copyLink')}
          tooltip={t('messageActions.copyLink')}
          data-message-action="copy-link"
          onClick={() =>
            copyText(props.link, t('messageActions.copyLinkFailed'))
          }
        />
      </Toolbar>
    </div>
  );
}
