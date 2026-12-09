import { t } from '@app/lib/i18n';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import {
  twoLineClampMarkdownTheme,
  unifiedListMarkdownTheme,
} from '@core/component/LexicalMarkdown/theme';
import { isMobile } from '@core/mobile/isMobile';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import { Button, cn } from '@ui';
import { type JSX, Show } from 'solid-js';

export type NotificationRowProps = {
  /** The row's element id, for `aria-activedescendant`. */
  id: string;
  /** Who it is from. */
  icon: JSX.Element;
  /** Who did it. */
  who: string;
  /** What it is about: a subject, channel, document, session or task. */
  what?: string;
  /** Titles containing user-supplied names render as plain text. */
  plainTextTitle?: boolean;
  /** What was said, as Markdown; at most two lines show. */
  body?: string;
  /** When the newest notification arrived, already formatted. */
  time: string;
  /** How many notifications the row stands for. */
  count: number;
  unfolded: boolean;
  unseen: boolean;
  highlighted: boolean;
  /** The last row of its date section, which has no separator below it. */
  endsSection?: boolean;
  /** Buttons that act on the notification, below its text. */
  actions?: JSX.Element;
  onClick: (event: MouseEvent) => void;
  onHover: () => void;
  onDone: () => void;
  onToggleStack: () => void;
};

/**
 * One notification inbox row, as tall as it has something to say: who did it,
 * what it is about, and what was said. Choosing it opens it. Rows sit flat on
 * the panel, each with a hairline below it that starts where its text does, as
 * in Messages; a section's last row has none. Several notifications show as a
 * stack: a phone unfolds it from a caret on the first line, and elsewhere a
 * caret with how many more there are sits at the bottom of the row and turns
 * into Hide once it is open, so it folds from where it unfolded. Unfolded, its
 * notifications list below it, indented to its text.
 * An unread row has a dot in the gutter left of its avatar, as in Messages; a
 * read row leaves the gutter empty, so avatars stay in line.
 * With a pointer, Mark done takes the time's place on hover, so nothing moves.
 * Touch marks done by swiping the row. A phone shows larger
 * text, and a read row fades its avatar, so unread ones stand out at a glance.
 */
export function NotificationRow(props: NotificationRowProps) {
  const isStack = () => props.count > 1;
  const isOpen = () => isStack() && props.unfolded;
  // A phone keeps the caret on the first line; a wider list shows it, with
  // how many more there are, at the bottom of the folded stack.
  const caretOnTop = () => isMobile();
  const toggle = (event: MouseEvent) => {
    event.stopPropagation();
    props.onToggleStack();
  };
  return (
    <div
      id={props.id}
      role="row"
      aria-selected={props.highlighted}
      data-notification-row=""
      data-stack={isStack() ? '' : undefined}
      data-unfolded={isOpen() ? '' : undefined}
      // Paints its own pressed grey below, so the avatar's cutout matches it.
      data-press-surface="self"
      class={cn(
        'group/notification relative w-full min-w-0 flex-1',
        // The list's hover and active tints laid over the panel, opaque so the
        // avatar's badge can cut itself out in the same color.
        'bg-(--inbox-row-surface) [--inbox-row-surface:var(--color-panel)]',
        props.highlighted
          ? '[--inbox-row-surface:color-mix(in_srgb,var(--color-panel),var(--color-content-0)_6%)]'
          : 'not-touch:hover:[--inbox-row-surface:color-mix(in_srgb,var(--color-panel),var(--color-content-0)_3%)]',
        // A tap leaves the row focused, which mustn't look chosen on a phone.
        'mobile:[--inbox-row-surface:var(--color-panel)]',
        // Pressed on touch (rowPress.ts): the shared press grey, the hover
        // tint twice over the panel, as one opaque color.
        '[&.touch-highlight]:[--inbox-row-surface:color-mix(in_srgb,color-mix(in_srgb,var(--color-panel),var(--color-content-0)_3%),var(--color-content-0)_3%)]'
      )}
      onMouseMove={() => props.onHover()}
      onClick={(event) => props.onClick(event)}
    >
      <div
        role="gridcell"
        class="relative flex gap-3 py-3 pr-4 pl-6 touch:min-h-[44px] mobile:pl-7"
      >
        <UnreadGutter unseen={props.unseen} />
        <span
          class={cn('shrink-0', !props.unseen && 'mobile:opacity-60')}
          data-card-avatar=""
        >
          {props.icon}
        </span>
        <div class="min-w-0 flex-1">
          <div class="flex min-w-0 items-center gap-2">
            <span
              data-card-who=""
              class={cn(
                'min-w-0 flex-1 truncate text-sm mobile:text-base mobile:leading-[22px]',
                props.unseen
                  ? 'font-medium text-ink'
                  : 'text-ink-muted mobile:text-ink-extra-muted'
              )}
            >
              {/* Message and comment text carries mention and link markup;
                  inert, so pressing it presses the row. */}
              <Show when={!props.plainTextTitle} fallback={props.who}>
                <StaticMarkdown
                  inert
                  markdown={props.who}
                  singleLine
                  theme={unifiedListMarkdownTheme}
                />
              </Show>
            </span>
            <span
              data-card-time=""
              class={cn(
                'relative shrink-0 text-xs mobile:text-[13px] mobile:leading-[18px]',
                props.unseen
                  ? 'text-ink-extra-muted mobile:text-ink-muted'
                  : 'text-ink-extra-muted/80'
              )}
            >
              <span class="block not-touch:group-hover/notification:invisible">
                {props.time}
              </span>
              {/* Touch marks done by swiping the row instead. */}
              <span class="absolute top-1/2 -right-1.5 hidden -translate-y-1/2 not-touch:group-hover/notification:block">
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('notificationsInbox.markDone')}
                  tooltip={t('notificationsInbox.markDone')}
                  onClick={(event) => {
                    event.stopPropagation();
                    props.onDone();
                  }}
                >
                  <CheckIcon class="size-4" />
                </Button>
              </span>
            </span>
            <Show when={isStack() && caretOnTop()}>
              <Button
                size="icon-xs"
                variant="ghost"
                // Its frame is taller than the line; it shouldn't grow the row.
                class="-my-1 shrink-0 touch:-my-3 touch:-mr-1"
                data-stack-toggle=""
                aria-expanded={props.unfolded}
                aria-label={t('notificationsInbox.stackToggle', {
                  count: props.count,
                })}
                tooltip={
                  props.unfolded
                    ? t('notificationsInbox.stackHide')
                    : t('notificationsInbox.stackShow')
                }
                onClick={toggle}
              >
                <CaretDownIcon
                  class={cn(
                    'size-3.5 text-ink-extra-muted',
                    props.unfolded && 'rotate-180'
                  )}
                />
              </Button>
            </Show>
          </div>
          <Show when={props.what}>
            {(what) => (
              <div
                data-card-what=""
                class={cn(
                  'mt-px truncate text-[13px] leading-[18px] mobile:text-sm mobile:leading-5',
                  props.unseen
                    ? 'text-ink'
                    : 'text-ink-muted mobile:text-ink-extra-muted'
                )}
              >
                <Show when={!props.plainTextTitle} fallback={what()}>
                  <StaticMarkdown
                    inert
                    markdown={what()}
                    singleLine
                    theme={unifiedListMarkdownTheme}
                  />
                </Show>
              </div>
            )}
          </Show>
          <Show when={props.body}>
            {(body) => (
              <div
                data-card-body=""
                class={cn(
                  'mt-0.5 text-xs mobile:text-[13px] mobile:leading-[18px]',
                  props.unseen
                    ? 'text-ink-extra-muted'
                    : 'text-ink-extra-muted/80'
                )}
              >
                {/* An agent's message can run to many paragraphs and lists. */}
                <StaticMarkdown
                  inert
                  markdown={body()}
                  singleLine
                  theme={twoLineClampMarkdownTheme}
                />
              </div>
            )}
          </Show>
          <Show when={props.actions}>
            <div
              class="mt-2.5 flex flex-wrap gap-2"
              onClick={(event) => event.stopPropagation()}
            >
              {props.actions}
            </div>
          </Show>
          {/* Unfolded, it reads Hide, as the one below the stack's last
              notification does. */}
          <Show when={isStack() && !caretOnTop()}>
            <StackFoldButton
              count={props.count}
              unfolded={props.unfolded}
              onToggle={toggle}
            />
          </Show>
        </div>
      </div>
      <Show when={!isOpen() && !props.endsSection}>
        <RowSeparator />
      </Show>
    </div>
  );
}

/**
 * The hairline below a row, from where its text starts to the right edge.
 * `nested` starts it at an unfolded notification's text instead.
 */
export function RowSeparator(props: { nested?: boolean }) {
  return (
    <span
      aria-hidden="true"
      data-row-separator=""
      class={cn(
        'pointer-events-none absolute right-0 bottom-0 h-px bg-edge',
        props.nested
          ? 'left-[84px] mobile:left-[114px]'
          : 'left-[60px] mobile:left-[80px]'
      )}
    />
  );
}

/**
 * The gutter left of a row's avatar, as tall as the avatar, with the unread
 * dot centered in it. `nested` puts it just left of an unfolded notification's
 * smaller avatar, in the room its indent leaves.
 */
export function UnreadGutter(props: { unseen: boolean; nested?: boolean }) {
  return (
    <Show when={props.unseen}>
      <span
        class={cn(
          'pointer-events-none absolute flex items-center justify-center',
          props.nested
            ? 'top-2 left-12 h-4 w-3 mobile:top-2.5 mobile:left-[66px] mobile:h-6 mobile:w-3.5'
            : 'top-3 left-0 h-6 w-6 mobile:h-10 mobile:w-7'
        )}
      >
        <span
          aria-label={t('notificationsInbox.unread')}
          data-unread-dot=""
          class="size-1.5 rounded-full bg-accent mobile:size-2"
        />
      </span>
    </Show>
  );
}

/**
 * A stack's caret, with what it does: how many more there are while it is
 * folded, or Hide once it is open. Its row and, once open, its last
 * notification show it.
 */
export function StackFoldButton(props: {
  /** How many notifications the stack stands for. */
  count: number;
  unfolded: boolean;
  onToggle: (event: MouseEvent) => void;
}) {
  return (
    <Button
      variant="ghost"
      size="xs"
      class="mt-1 -mb-1 -ml-1.5 gap-1 px-1.5 font-medium text-ink-extra-muted"
      data-stack-toggle=""
      aria-expanded={props.unfolded}
      aria-label={t('notificationsInbox.stackToggle', { count: props.count })}
      onClick={(event) => props.onToggle(event)}
    >
      <CaretDownIcon
        class={cn('size-3.5 shrink-0', props.unfolded && 'rotate-180')}
      />
      {props.unfolded
        ? t('notificationsInbox.stackHideShort')
        : t('notificationsInbox.stackShowMore', { count: props.count - 1 })}
    </Button>
  );
}
