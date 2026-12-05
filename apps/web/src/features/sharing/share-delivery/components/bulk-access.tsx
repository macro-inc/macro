import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { CustomScrollbar } from '@core/component/CustomScrollbar';
import { ShareCard } from '@core/component/TopBar/ShareDialogFrame';
import { ScrollIndicators } from '@core/component/VerticalScrollIndicators';
import { isMobile } from '@core/mobile/isMobile';
import UserCircle from '@icon/system/regular/user-circle.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Button, cn } from '@ui';
import { createSignal, For, type JSX, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  AccessAction,
  AccessItem,
  AccessOutcome,
  AccessSummary,
  LinkScope,
  Recipient,
  RecipientSummary,
} from '../core/bulk-access';
import type { ChannelAccessLevel } from '../core/share-item';
import type { BulkAccessStatus } from '../primitives/create-bulk-access';

const LEVEL_LABELS = {
  view: 'Can view',
  comment: 'Can comment',
  edit: 'Can edit',
  mixed: 'Mixed access',
} as const satisfies Record<ChannelAccessLevel | 'mixed', string>;

const LINK_LABELS = {
  PUBLIC: 'Anyone with the link',
  TEAM: 'Team members with the link',
  mixed: 'Anyone or team members with the link',
} as const satisfies Record<LinkScope | 'mixed', string>;

const listFormat = new Intl.ListFormat('en', { type: 'conjunction' });

/**
 * Who has the selected items and the controls that take access away: a
 * recipient from every item that has them, link or team sharing, or all of it.
 */
export function BulkAccess(props: {
  summary: AccessSummary;
  status: BulkAccessStatus;
  /** The share form is sending; nothing here starts until it settles. */
  locked: boolean;
  recipientLabel: (recipient: Recipient) => JSX.Element;
  recipientName: (recipient: Recipient) => string;
  onRun: (action: AccessAction) => void;
  onRetry: () => void;
}) {
  const [confirming, setConfirming] = createSignal(false);
  const [scrollRef, setScrollRef] = createSignal<HTMLElement>();
  const applying = () => props.status.t === 'applying';
  const disabled = () => props.locked || applying();
  const total = () => props.summary.total;
  const run = (action: AccessAction) => {
    setConfirming(false);
    props.onRun(action);
  };
  const hasGeneral = () =>
    props.summary.link.applicable > 0 ||
    props.summary.team.applicable > 0 ||
    props.summary.shared.length > 0;

  return (
    <ShareCard
      header={
        <h3 class="min-w-0 truncate text-sm font-medium">Current access</h3>
      }
    >
      <div class="relative">
        <ScrollIndicators scrollRef={scrollRef} noBorderStart noBorderEnd />
        <CustomScrollbar scrollContainer={scrollRef} />
        {/* Below the share card, the dialog doesn't scroll: this card does,
            within what is left of the window. The drawer scrolls itself. */}
        <section
          ref={setScrollRef}
          aria-label="Current access"
          class={cn(
            'grid gap-4 overflow-y-auto scrollbar-hidden p-4 text-sm text-ink',
            !isMobile() && 'max-h-[max(12rem,calc(100dvh-32rem))]'
          )}
        >
          <AccessNotices summary={props.summary} />

          <div class="grid gap-3">
            <h4 class="text-xs font-medium text-ink-muted">
              People with access
            </h4>
            <Switch>
              <Match when={props.summary.loading}>
                <AccessSkeleton />
              </Match>
              <Match when={props.summary.recipients.length > 0}>
                <ul class="grid gap-3" aria-label="People with access">
                  <For each={props.summary.recipients}>
                    {(summary) => (
                      <RecipientRow
                        summary={summary}
                        total={total()}
                        label={props.recipientLabel(summary.recipient)}
                        name={props.recipientName(summary.recipient)}
                        disabled={disabled()}
                        onRemove={(name) =>
                          run({
                            t: 'remove',
                            recipient: summary.recipient,
                            name,
                          })
                        }
                      />
                    )}
                  </For>
                </ul>
              </Match>
              <Match when={props.summary.loaded > 0}>
                <p class="text-ink-muted">
                  No one else has been added to these items.
                </p>
              </Match>
            </Switch>
          </div>

          <Show when={!props.summary.loading && hasGeneral()}>
            <div class="grid gap-3 border-t border-edge-muted pt-4">
              <h4 class="text-xs font-medium text-ink-muted">General access</h4>
              <Show when={props.summary.link.applicable > 0}>
                <SettingRow
                  title="Link sharing"
                  state={linkState(props.summary)}
                  action={
                    <Show when={props.summary.link.on.length > 0}>
                      <Button
                        variant="secondary"
                        size="sm"
                        disabled={disabled()}
                        onClick={() => run({ t: 'link-off' })}
                      >
                        Turn off link sharing
                      </Button>
                    </Show>
                  }
                />
              </Show>
              <Show when={props.summary.team.applicable > 0}>
                <SettingRow
                  title="Team access"
                  state={teamState(props.summary)}
                  action={
                    <Show when={props.summary.team.on.length > 0}>
                      <Button
                        variant="secondary"
                        size="sm"
                        disabled={disabled()}
                        onClick={() => run({ t: 'team-off' })}
                      >
                        Turn off team access
                      </Button>
                    </Show>
                  }
                />
              </Show>
              <Show when={props.summary.shared.length > 0}>
                <Show
                  when={confirming()}
                  fallback={
                    <SettingRow
                      title="Restrict to only you"
                      state="Remove everyone above and turn off link and team sharing."
                      action={
                        <Button
                          variant="secondary"
                          size="sm"
                          disabled={disabled()}
                          onClick={() => setConfirming(true)}
                        >
                          Restrict access
                        </Button>
                      }
                    />
                  }
                >
                  <div
                    role="group"
                    aria-label="Confirm restricting access"
                    class="grid gap-2 rounded-xl border border-edge-muted p-3"
                  >
                    <p>
                      Restrict {itemCount(props.summary.shared.length)} to only
                      you? Everyone listed above loses access, and link and team
                      sharing turn off.
                    </p>
                    <div class="flex justify-end gap-2">
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => setConfirming(false)}
                      >
                        Keep access
                      </Button>
                      <Button
                        variant="danger"
                        size="sm"
                        disabled={disabled()}
                        onClick={() => run({ t: 'restrict' })}
                      >
                        Restrict {itemCount(props.summary.shared.length)}
                      </Button>
                    </div>
                  </div>
                </Show>
              </Show>
            </div>
          </Show>

          <AccessStatus
            status={props.status}
            onRetry={props.onRetry}
            disabled={disabled()}
          />
        </section>
      </div>
    </ShareCard>
  );
}

/** A channel or conversation an item is shared with, as its Share dialog lists it. */
export function ChannelRecipientLabel(props: {
  name: string;
  direct: boolean;
}) {
  return (
    <>
      <Show
        when={props.direct}
        fallback={<UsersIcon class="size-4 shrink-0" />}
      >
        <UserCircle class="size-4 shrink-0" />
      </Show>
      <span class="truncate font-medium">{props.name}</span>
    </>
  );
}

function RecipientRow(props: {
  summary: RecipientSummary;
  total: number;
  label: JSX.Element;
  name: string;
  disabled: boolean;
  onRemove: (name: string) => void;
}) {
  const count = () => props.summary.items.length;
  return (
    <li class="flex items-center justify-between gap-3">
      <div class="flex min-w-0 items-center gap-2">{props.label}</div>
      <div class="flex shrink-0 items-center gap-3">
        <span class="text-xs text-ink-muted">
          {count() === props.total
            ? `All ${props.total} items`
            : `${count()} of ${props.total} items`}
        </span>
        <span class="text-xs text-ink-muted">
          {LEVEL_LABELS[props.summary.level]}
        </span>
        <Button
          variant="ghost"
          size="sm"
          disabled={props.disabled}
          aria-label={`Remove ${props.name} from ${itemCount(count())}`}
          onClick={() => props.onRemove(props.name)}
        >
          Remove
        </Button>
      </div>
    </li>
  );
}

function SettingRow(props: {
  title: string;
  state: string;
  action: JSX.Element;
}) {
  return (
    <div class="flex items-center justify-between gap-3">
      <div class="grid min-w-0 gap-0.5">
        <span class="font-medium">{props.title}</span>
        <span class="text-xs text-ink-muted">{props.state}</span>
      </div>
      <div class="shrink-0">{props.action}</div>
    </div>
  );
}

function AccessNotices(props: { summary: AccessSummary }) {
  return (
    <Show
      when={props.summary.locked.length > 0 || props.summary.failed.length > 0}
    >
      <ul class="grid gap-1 text-ink-muted">
        <Show when={props.summary.locked.length > 0}>
          <li>
            You can't change sharing on {props.summary.locked.length} of{' '}
            {props.summary.total} items ({itemNames(props.summary.locked)}).
            Only an item's owner can.
          </li>
        </Show>
        <Show when={props.summary.failed.length > 0}>
          <li>
            Couldn't load who has {itemNames(props.summary.failed)}, so{' '}
            {props.summary.failed.length === 1 ? 'it is' : 'they are'} left out.
          </li>
        </Show>
      </ul>
    </Show>
  );
}

function AccessStatus(props: {
  status: BulkAccessStatus;
  onRetry: () => void;
  disabled: boolean;
}) {
  return (
    <div role="status" class="empty:hidden">
      {match(props.status)
        .with({ t: 'idle' }, () => null)
        .with({ t: 'applying' }, () => (
          <p class="text-ink-muted">Changing access…</p>
        ))
        .with({ t: 'done' }, ({ outcome }) => (
          <div class="flex items-center justify-between gap-3 border-t border-edge-muted pt-4">
            <p
              class={outcome.failed.length > 0 ? 'text-ink' : 'text-ink-muted'}
            >
              {outcomeText(outcome)}
            </p>
            <Show when={outcome.failed.length > 0}>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.disabled}
                onClick={() => props.onRetry()}
              >
                Try again
              </Button>
            </Show>
          </div>
        ))
        .exhaustive()}
    </div>
  );
}

function AccessSkeleton() {
  return (
    <ListSkeleton.Root label="Loading who has access">
      <div class="grid gap-3">
        <For each={[0, 1]}>
          {() => (
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <ListSkeleton.Bar class="size-4 shrink-0" />
                <ListSkeleton.Bar class="h-3 w-32" />
              </div>
              <ListSkeleton.Bar class="h-3 w-24" />
            </div>
          )}
        </For>
      </div>
    </ListSkeleton.Root>
  );
}

function linkState(summary: AccessSummary): string {
  const { on, applicable, scope } = summary.link;
  if (on.length === 0 || scope === undefined)
    return applicable === 1 ? 'Off' : `Off on all ${applicable} items`;
  return `${LINK_LABELS[scope]} · ${coverage(on.length, applicable)}`;
}

function teamState(summary: AccessSummary): string {
  const { on, applicable } = summary.team;
  if (on.length === 0)
    return applicable === 1 ? 'Off' : `Off on all ${applicable} items`;
  return `On · ${coverage(on.length, applicable)}`;
}

function coverage(count: number, of: number): string {
  if (count === of) return of === 1 ? '1 item' : `all ${of} items`;
  return `${count} of ${of} items`;
}

function outcomeText(outcome: AccessOutcome): string {
  const changed = itemCount(outcome.changed.length);
  if (outcome.failed.length === 0) {
    return match(outcome.action)
      .with({ t: 'remove' }, ({ name }) => `Removed ${name} from ${changed}.`)
      .with({ t: 'link-off' }, () => `Turned off link sharing on ${changed}.`)
      .with({ t: 'team-off' }, () => `Turned off team access on ${changed}.`)
      .with({ t: 'restrict' }, () => `Restricted ${changed} to only you.`)
      .exhaustive();
  }
  const names = itemNames(outcome.failed.map(({ change }) => change));
  const refused = outcome.failed.some(
    ({ error }) => error.kind === 'not-allowed'
  );
  return [
    `Couldn't change ${outcome.failed.length} of ${outcome.attempted} items: ${names}.`,
    refused ? 'Only their owner can change who has them.' : '',
  ]
    .filter(Boolean)
    .join(' ');
}

function itemCount(count: number): string {
  return count === 1 ? '1 item' : `${count} items`;
}

function itemNames(items: readonly Pick<AccessItem, 'name'>[]): string {
  const names = items.map((item) => item.name || 'Untitled');
  return listFormat.format(
    names.length > 3
      ? [...names.slice(0, 2), `${names.length - 2} more`]
      : names
  );
}
