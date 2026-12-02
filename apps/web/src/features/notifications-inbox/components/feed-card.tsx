import { t } from '@app/lib/i18n';
import { Card, cn } from '@ui';
import { children, type JSX, Show } from 'solid-js';

type FeedCardProps = {
  /** The row the card stands for, which the feed finds it by. */
  rowId: string;
  /** Who the row is from, as its list row shows. */
  icon: JSX.Element;
  /** The row's first line: who did it. */
  title: string;
  /** What it is about, when that isn't who. */
  subject?: string;
  /** The kind of notification, with how many when the row is a stack. */
  label: string;
  unseen: boolean;
  /** The row the view shows, which the card outlines. */
  selected: boolean;
  /** The row the list's keys are on, which the card marks more quietly. */
  focused: boolean;
  /** A press on the card away from its controls. */
  onSelect: () => void;
  /** What the notification says, and where the reader answers it. */
  children: JSX.Element;
  /** The row's own answers, under its content; a row with none has no footer. */
  answers?: JSX.Element;
  /** What the reader does with the row, outside the card on its right. */
  rail: JSX.Element;
};

/** A press on a control, a menu, an editor or an embedded view is its own. */
export const pressesControl = (event: MouseEvent) =>
  event.target instanceof Element &&
  event.target.closest(
    'button, a, input, [contenteditable], [role="menu"], [data-feed-embed]'
  ) !== null;

/**
 * One inbox row of the feed: a card with its sender and title as the list
 * row has them, what kind of notification it is and its content, and beside
 * the card the rail of what the reader does with the row. In a pane wide
 * enough the rail hangs outside the feed's column, which the card then fills.
 */
export function FeedCard(props: FeedCardProps) {
  const titleId = () => `feed-card-title-${props.rowId}`;
  const answers = children(() => props.answers);
  return (
    <div
      data-feed-row={props.rowId}
      class="flex min-w-0 items-start gap-3 @min-[84rem]/feed:-mr-[3.75rem]"
    >
      <Card
        variant="raised"
        role="article"
        aria-labelledby={titleId()}
        aria-current={props.selected}
        data-feed-card={props.rowId}
        data-feed-focused={props.focused ? '' : undefined}
        class={cn(
          'min-w-0 flex-1 [--inbox-row-surface:var(--color-composer)]',
          props.focused &&
            'outline outline-1 outline-offset-1 outline-edge-focus',
          props.selected &&
            'outline outline-1 outline-offset-1 outline-accent/60'
        )}
        onClick={(event) => {
          if (!pressesControl(event)) props.onSelect();
        }}
      >
        <Card.Header class="flex-row items-start gap-2.5">
          <span class="shrink-0">{props.icon}</span>
          <div class="flex min-w-0 flex-1 flex-col gap-0.5">
            <Card.Title id={titleId()} class="flex items-center gap-1.5">
              <Show when={props.unseen}>
                <span
                  role="img"
                  aria-label={t('notificationsInbox.unread')}
                  class="size-1.5 shrink-0 rounded-full bg-accent"
                />
              </Show>
              <span class="min-w-0 truncate">{props.title}</span>
            </Card.Title>
            <Show when={props.subject}>
              <Card.Description class="truncate">
                {props.subject}
              </Card.Description>
            </Show>
          </div>
          <Card.Metadata class="h-5 shrink-0 flex-nowrap whitespace-nowrap">
            {props.label}
          </Card.Metadata>
        </Card.Header>
        <Card.Body class="flex flex-col gap-3 pt-0">{props.children}</Card.Body>
        <Show when={answers.toArray().length > 0}>
          <Card.Footer class="justify-start">{answers()}</Card.Footer>
        </Show>
      </Card>
      <div
        data-feed-rail={props.rowId}
        class="flex w-12 shrink-0 flex-col items-center gap-2"
      >
        {props.rail}
      </div>
    </div>
  );
}
