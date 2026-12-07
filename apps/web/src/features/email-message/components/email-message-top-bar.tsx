import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { ShowFeatureFlag } from '@app/lib/analytics/posthog';
import { enableMessageTranslation } from '@core/constant/featureFlags';
import { deepEqual } from '@core/util/compareUtils';
import CaretRight from '@icon/system/regular/caret-right.svg';
import Checks from '@icon/system/regular/checks.svg';
import { Button, cn, Tooltip } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  type JSX,
  type Setter,
  Show,
} from 'solid-js';
import {
  getRecipientDisplayName,
  getSenderDisplayName,
} from '../core/email-user';
import { formatFullDate, formatShortDate } from '../core/format-email-date';
import {
  type ReadReceipt,
  readReceiptDetail,
  readReceiptLabel,
} from '../core/read-receipt';

import { EmailUserTooltip } from './email-user-tooltip';
import { type EmailMessageAction, MessageActions } from './message-actions';

interface EmailMessageTopBarProps {
  message: EmailMessage;
  focused: boolean;
  viewerEmail?: string;
  isTouch: boolean;
  readReceipt?: ReadReceipt;
  setExpandedBodyId: (id: string, expanded: boolean) => void;
  isBodyExpanded: Accessor<boolean>;
  expandedHeader: Accessor<boolean>;
  setExpandedHeader: Setter<boolean>;
  setFocusedMessageId: (messageId: string | undefined) => void;
  onReply?: (action: EmailMessageAction) => void;
  hiddenActions?: EmailMessageAction[];
  avatar?: JSX.Element;
  translationMountRef?: (element: HTMLSpanElement) => void;
}

interface Recipient {
  name?: string | null;
  email?: string | null;
}

function RecipientChip(props: { recipient: Recipient }): JSX.Element {
  return (
    <EmailUserTooltip recipient={props.recipient}>
      <span class="cursor-default whitespace-nowrap flex">
        <span class="text-ink">
          {props.recipient.name ?? props.recipient.email}
        </span>
        <Show when={props.recipient.name && props.recipient.email}>
          <span class="text-ink-extra-muted ml-1.5">
            {props.recipient.email}
          </span>
        </Show>
      </span>
    </EmailUserTooltip>
  );
}

function DetailRow(props: {
  label: string;
  recipients: Recipient[];
}): JSX.Element {
  return (
    <Show when={props.recipients.length > 0}>
      <div class="flex flex-row gap-3 text-xs items-center">
        <div class="text-ink-extra-muted flex items-center shrink-0 w-10 pt-0.5">
          {props.label}
        </div>
        <div class="flex flex-row flex-wrap gap-y-1 select-text cursor-text min-w-0">
          <For each={props.recipients}>
            {(r, index) => (
              <>
                <RecipientChip recipient={r} />
                <Show when={index() < props.recipients.length - 1}>
                  <span class="text-ink-extra-muted mr-2">,</span>
                </Show>
              </>
            )}
          </For>
        </div>
      </div>
    </Show>
  );
}

function ExpandedDetails(props: {
  message: EmailMessage;
  readReceipt?: ReadReceipt;
}): JSX.Element {
  // Thread refreshes replace message objects; equal recipients keep their rows
  // (and any text selected in them).
  const byValue = { equals: deepEqual };
  const fromRecipients = createMemo(
    () => (props.message.from ? [props.message.from] : []),
    undefined,
    byValue
  );
  const to = createMemo(() => props.message.to, undefined, byValue);
  const cc = createMemo(() => props.message.cc, undefined, byValue);
  const bcc = createMemo(() => props.message.bcc, undefined, byValue);

  return (
    <div class="mt-2.5 py-3 border-y border-ink-muted/8 flex flex-col gap-1.5 text-xs">
      <DetailRow label="From" recipients={fromRecipients()} />
      <DetailRow label="To" recipients={to()} />
      <DetailRow label="Cc" recipients={cc()} />
      <DetailRow label="Bcc" recipients={bcc()} />
      <Show when={props.message.internal_date_ts}>
        <div class="text-xs text-ink-extra-muted tabular-nums mt-1.5 select-text cursor-text">
          {formatFullDate(props.message.internal_date_ts!)}
        </div>
      </Show>
      {/* Tooltips don't open on touch, so the full receipt also lives here. */}
      <Show when={props.readReceipt}>
        {(receipt) => (
          <div class="text-xs text-ink-extra-muted tabular-nums select-text cursor-text">
            {readReceiptDetail(receipt())}
          </div>
        )}
      </Show>
    </div>
  );
}

function ReadReceiptStatus(props: { receipt: ReadReceipt }): JSX.Element {
  const opened = () => props.receipt.openCount > 0;
  return (
    <Tooltip as="span" label={readReceiptDetail(props.receipt)}>
      <span
        class={cn(
          'flex items-center gap-1 shrink-0 text-xs whitespace-nowrap',
          opened() ? 'text-accent' : 'text-ink-extra-muted/60'
        )}
      >
        <Checks class="size-3.5" aria-hidden="true" />
        {readReceiptLabel(props.receipt)}
      </span>
    </Tooltip>
  );
}

function CollapsedRecipientList(props: {
  recipients: Recipient[];
  currentUserEmail?: string;
}): JSX.Element {
  return (
    <For each={props.recipients}>
      {(r, index) => {
        const displayName = () =>
          getRecipientDisplayName(r, props.currentUserEmail);
        const isLast = () => index() === props.recipients.length - 1;
        const isSecondToLast = () => index() === props.recipients.length - 2;
        return (
          <>
            <EmailUserTooltip recipient={r}>
              <span class="cursor-default">{displayName()}</span>
            </EmailUserTooltip>
            <Show when={!isLast()}>
              <span>{isSecondToLast() ? ' & ' : ', '}</span>
            </Show>
          </>
        );
      }}
    </For>
  );
}

function HeaderTopRow(props: {
  senderName: string;
  showHeaderToggle: boolean;
  isExpanded: boolean;
  onToggle: () => void;
  message: EmailMessage;
  focused: boolean;
  onReply?: (action: EmailMessageAction) => void;
  hiddenActions?: EmailMessageAction[];
  currentUserEmail?: string;
  readReceipt?: ReadReceipt;
  translationMountRef?: (element: HTMLSpanElement) => void;
}): JSX.Element {
  const allRecipients = createMemo(
    () => [...props.message.to, ...props.message.cc],
    undefined,
    { equals: deepEqual }
  );

  return (
    <div class="flex flex-row w-full min-w-0 flex-1 items-center gap-2 text-sm">
      <div class="flex flex-row items-center gap-1.5 min-w-0 flex-1">
        <EmailUserTooltip recipient={props.message.from}>
          <span class="text-ink font-medium">{props.senderName}</span>
        </EmailUserTooltip>
        <span class="text-ink-extra-muted/60 truncate">
          to{' '}
          <CollapsedRecipientList
            recipients={allRecipients()}
            currentUserEmail={props.currentUserEmail}
          />
        </span>
        <div
          classList={{
            'opacity-0': !props.showHeaderToggle,
            'opacity-100': props.showHeaderToggle,
          }}
        >
          <Tooltip
            label={
              props.isExpanded
                ? 'Collapse Message Header'
                : 'Expand Message Header'
            }
          >
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={(e) => {
                e.stopPropagation();
                props.onToggle();
              }}
            >
              <CaretRight
                class={cn(
                  'size-3! text-ink-muted transition-transform duration-150 ease-out',
                  props.isExpanded && 'rotate-90'
                )}
              />
            </Button>
          </Tooltip>
        </div>
      </div>
      <div class="flex flex-row items-center shrink-0">
        <ShowFeatureFlag flag={enableMessageTranslation}>
          <span
            ref={(element) => props.translationMountRef?.(element)}
            class="contents"
          />
        </ShowFeatureFlag>
        <MessageActions
          message={props.message}
          showActions={true}
          onReply={props.onReply}
          hiddenActions={props.hiddenActions}
        />
      </div>
      <Show when={props.readReceipt}>
        {(receipt) => <ReadReceiptStatus receipt={receipt()} />}
      </Show>
      <Show when={props.message.internal_date_ts}>
        <Tooltip
          as="span"
          label={formatFullDate(props.message.internal_date_ts!)}
        >
          <span class="text-ink-extra-muted/60 tabular-nums shrink-0">
            {formatShortDate(props.message.internal_date_ts!)}
          </span>
        </Tooltip>
      </Show>
    </div>
  );
}

export function EmailMessageTopBar(props: EmailMessageTopBarProps) {
  const [isHovering, setIsHovering] = createSignal(false);
  const userEmail = () => props.viewerEmail;

  const senderName = () => getSenderDisplayName(props.message, userEmail());

  const showHeaderToggle = () =>
    isHovering() ||
    props.expandedHeader() ||
    (props.isTouch && props.isBodyExpanded());

  const handleHeaderClick = (e: MouseEvent) => {
    const id = props.message.db_id;
    if (id) props.setFocusedMessageId(id);
    const target = e.target;
    if (target instanceof Element && target.closest('[data-button]')) {
      return;
    }
    if (id) props.setExpandedBodyId(id, false);
    // The header consumed the click. Without this the card sees an
    // already-collapsed row on the way up and expands it straight back.
    e.stopPropagation();
  };

  return (
    <div
      class="ph-no-capture flex flex-col w-full"
      onMouseEnter={() => setIsHovering(true)}
      onMouseLeave={() => setIsHovering(false)}
    >
      <Show when={props.isBodyExpanded()}>
        <div
          class="flex items-center min-h-6 gap-2"
          onClick={handleHeaderClick}
        >
          {props.avatar}
          <HeaderTopRow
            senderName={senderName()}
            showHeaderToggle={showHeaderToggle()}
            isExpanded={props.expandedHeader()}
            onToggle={() => props.setExpandedHeader(!props.expandedHeader())}
            message={props.message}
            focused={props.focused}
            onReply={props.onReply}
            hiddenActions={props.hiddenActions}
            currentUserEmail={userEmail()}
            readReceipt={props.readReceipt}
            translationMountRef={props.translationMountRef}
          />
        </div>
        <Show when={props.expandedHeader()}>
          <ExpandedDetails
            message={props.message}
            readReceipt={props.readReceipt}
          />
        </Show>
      </Show>
    </div>
  );
}
