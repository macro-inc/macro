import { t } from '@app/lib/i18n';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Button } from '@ui';
import type { JSX } from 'solid-js';

type FeedRailProps = {
  onDone: () => void;
  /** Open what the row is about in place of the inbox, or beside it. */
  onOpen: (options: { newSplit: boolean }) => void;
  /** The row's More menu, the rail's last button. */
  menu: JSX.Element;
};

/**
 * What a reader does with a row, beside its card: mark it done, open it
 * (Shift opens it in a new split), and the rest behind More.
 */
export function FeedRail(props: FeedRailProps) {
  return (
    <>
      <Button
        size="icon-xl"
        variant="secondary"
        aria-label={t('notificationsInbox.markDone')}
        tooltip={t('notificationsInbox.markDone')}
        onClick={() => props.onDone()}
      >
        <CheckIcon class="size-6 text-success" />
      </Button>
      <Button
        size="icon-xl"
        variant="secondary"
        aria-label={t('notificationsInbox.actionOpen')}
        tooltip={t('notificationsInbox.actionOpen')}
        onClick={(event) => props.onOpen({ newSplit: event.shiftKey })}
      >
        <ArrowSquareOutIcon class="size-6" />
      </Button>
      {props.menu}
    </>
  );
}
