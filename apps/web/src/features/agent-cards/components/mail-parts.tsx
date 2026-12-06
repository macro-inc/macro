import { formatLocale, t } from '@app/lib/i18n';
import Envelope from '@icon/system/regular/envelope-simple.svg';
import Paperclip from '@icon/system/regular/paperclip.svg';
import { Item } from '@ui';
import { Show } from 'solid-js';
import { Skeleton } from './kit/parts';

/** The envelope an email card leads with. */
export function MailMedia() {
  return (
    <Item.Media class="self-center text-ink-muted" aria-hidden="true">
      <Envelope class="size-5" />
    </Item.Media>
  );
}

/** Today's time, else the day: `3:04 PM`, `Nov 28`. */
export function mailTime(date: Date, now = new Date()): string {
  const today = date.toDateString() === now.toDateString();
  return new Intl.DateTimeFormat(
    formatLocale(),
    today
      ? { hour: 'numeric', minute: '2-digit' }
      : { month: 'short', day: 'numeric' }
  ).format(date);
}

/** Names on one line: the first two, then how many more. */
export function namesLine(names: readonly string[]): string {
  const shown = names.slice(0, 2).join(', ');
  const more = names.length - 2;
  if (more <= 0) return shown;
  return t('agentCards.andMore', { names: shown, count: more });
}

/** An email's opening text, two lines at most. */
export function MailExcerpt(props: { text: string }) {
  return (
    <Show when={props.text}>
      <p
        class="line-clamp-2 text-sm leading-5 text-ink-muted"
        data-card-excerpt
      >
        {props.text}
      </p>
    </Show>
  );
}

/** How many files an email carries, when it carries any. */
export function MailAttachments(props: { count: number }) {
  return (
    <Show when={props.count > 0}>
      <span class="flex items-center gap-1 text-xs text-ink-subtle">
        <Paperclip class="size-3.5" aria-hidden="true" />
        {t('agentCards.attachments', { count: props.count })}
      </span>
    </Show>
  );
}

/**
 * The shape of a loaded email card while it loads, so the card keeps its
 * height when the email arrives.
 */
export function MailSkeletonBody() {
  return (
    <div class="flex flex-col gap-2 py-1" aria-hidden="true">
      <Skeleton width="54%" />
      <Skeleton width="92%" />
      <Skeleton width="70%" />
    </div>
  );
}
