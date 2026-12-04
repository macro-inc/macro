import { formatLocale, t } from '@app/lib/i18n';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import EnvelopeIcon from '@icon/system/regular/envelope-simple.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import WarningIcon from '@icon/system/regular/warning.svg';
import {
  useTeamAgentMailbox,
  useTeamAgentMailMessage,
} from '@queries/team-agents/mail';
import type {
  TeamAgentMail,
  TeamAgentMailRow,
} from '@queries/team-agents/mail-model';
import type { TeamAgent } from '@service-auth/team-agents';
import type { TeamAgentMailboxFailure } from '@service-storage/graphql/generated/graphql';
import { Button, CopyButton, Item } from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { MailBody } from '../../components/mail-body';
import type { MailBodyContent } from '../../core/mail-body';
import { retryWhen } from '../../core/mailbox-setup';
import {
  PaneError,
  PaneHeading,
  PaneLoading,
  PaneMessage,
} from './pane-states';

function failureReason(reason: TeamAgentMailboxFailure): string {
  return match(reason)
    .with('MAILBOX_LIMIT', () => t('teammateSidebar.mailFailureLimit'))
    .with('PROVIDER_UNAVAILABLE', () =>
      t('teammateSidebar.mailFailureUnavailable')
    )
    .with('REJECTED', () => t('teammateSidebar.mailFailureRejected'))
    .with('KEY_REFUSED', () => t('teammateSidebar.mailFailureKey'))
    .with('TEAMMATES_OFF', () => t('teammateSidebar.mailFailureOff'))
    .with('INTERNAL', () => t('teammateSidebar.mailFailureInternal'))
    .exhaustive(() => t('teammateSidebar.mailFailureInternal'));
}

function formatMailTime(value: string | null | undefined): string {
  if (!value) return '';
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  }).format(new Date(value));
}

/**
 * Where a send the agent made stands, when it is not simply sent: a queued
 * send says when it goes out, a refused one that it never did.
 */
function sendStatus(message: TeamAgentMailRow): string | undefined {
  return match(message.sendState)
    .with('QUEUED', () =>
      t('teammateSidebar.mailQueued', {
        time: formatMailTime(message.sendAt),
      })
    )
    .with('FAILED', () => t('teammateSidebar.mailNotSent'))
    .otherwise(() => undefined);
}

/** The provider's verdict is advisory; only a strong match is worth a warning. */
function InjectionWarning(props: { message: TeamAgentMailRow }) {
  return (
    <Show when={props.message.injectionRisk === 'HIGH'}>
      <span
        data-teammate-mail-injection-risk
        class="flex items-center gap-1 text-xs text-warning-ink"
      >
        <WarningIcon class="size-3.5 shrink-0" />
        {t('teammateSidebar.mailInjectionRisk')}
      </span>
    </Show>
  );
}

/** The one place a read's message becomes the body the pane shows. */
function mailBody(message: TeamAgentMail): MailBodyContent {
  return {
    html: message.htmlBody,
    replylessHtml: message.replylessHtmlBody,
    text: message.textBody,
  };
}

/**
 * The teammate's own mailbox, read-only: its address, its recent mail, and
 * one message at a time. The mail is the agent's own and untrusted: an HTML
 * body goes through the email renderer with remote images blocked.
 */
export function MailPane(props: { agent: TeamAgent }) {
  // The address and the first page of mail come in one read.
  const { query: mailbox } = useTeamAgentMailbox(() => props.agent.userId);
  const [openId, setOpenId] = createSignal<string>();
  const current = () => mailbox.data ?? undefined;
  const address = () => current()?.address ?? undefined;
  const failedSetup = () => {
    const setup = current()?.setup;
    return setup?.state === 'FAILED' ? setup : undefined;
  };

  return (
    <div data-teammate-mail class="flex min-h-0 flex-1 flex-col">
      <Switch>
        <Match when={mailbox.isPending}>
          <PaneLoading rows={3} />
        </Match>
        <Match when={!current() && mailbox.isError}>
          <PaneError
            title={t('teammateSidebar.mailFailed')}
            onRetry={() => mailbox.refetch()}
          />
        </Match>
        {/* The server answers null to anyone but the team's owner and admins. */}
        <Match when={mailbox.data === null}>
          <PaneMessage title={t('teammateSidebar.adminsOnly')} />
        </Match>
        <Match when={!address() && failedSetup()}>
          {(failed) => (
            <PaneMessage
              title={t('teammateSidebar.mailSetupFailed', {
                name: props.agent.name,
              })}
              description={t('teammateSidebar.mailSetupRetry', {
                reason: failureReason(failed().reason ?? 'INTERNAL'),
                when: retryWhen(
                  failed().retryAt ?? '',
                  new Date(),
                  formatLocale()
                ),
              })}
            />
          )}
        </Match>
        <Match when={!address()}>
          <PaneMessage
            title={t('teammateSidebar.mailSettingUp', {
              name: props.agent.name,
            })}
          />
        </Match>
        <Match when={address()}>
          {(shown) => (
            <>
              <PaneHeading title={t('teammateSidebar.mail')} />
              <div class="flex items-center gap-2 px-4 pb-3">
                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span class="text-xs text-ink-muted">
                    {t('teammateSidebar.mailAddress')}
                  </span>
                  <MailAddress address={shown()} />
                </div>
                <CopyButton
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('teammateSidebar.copyAddress')}
                  tooltip={t('teammateSidebar.copyAddress')}
                  icon={<CopyIcon class="size-4" />}
                  onClick={() => navigator.clipboard.writeText(shown())}
                />
              </div>
              <Show when={current()?.notice}>
                {(notice) => (
                  <p class="px-4 pb-3 text-xs text-ink-muted">{notice()}</p>
                )}
              </Show>
              {/* The address stays on top while a message is open. */}
              <Show
                when={openId()}
                fallback={<MailList mail={mailbox} onOpen={setOpenId} />}
              >
                {(messageId) => (
                  <MailMessage
                    messageId={messageId()}
                    onBack={() => setOpenId(undefined)}
                  />
                )}
              </Show>
            </>
          )}
        </Match>
      </Switch>
    </div>
  );
}

/**
 * The whole address, never cut short: a narrow panel breaks it before the
 * `@` first, and inside a part only when that part alone is too wide.
 */
function MailAddress(props: { address: string }) {
  const at = () => props.address.lastIndexOf('@');
  return (
    <span
      data-teammate-mail-address
      class="text-sm text-ink [overflow-wrap:anywhere]"
    >
      <Show when={at() > 0} fallback={props.address}>
        {props.address.slice(0, at())}
        <wbr />
        {props.address.slice(at())}
      </Show>
    </span>
  );
}

function MailList(props: {
  mail: ReturnType<typeof useTeamAgentMailbox>['query'];
  onOpen: (messageId: string) => void;
}) {
  const mail = props.mail;
  const messages = (): TeamAgentMailRow[] => mail.data?.messages ?? [];

  return (
    <Switch>
      <Match when={mail.isPending}>
        <PaneLoading rows={4} />
      </Match>
      <Match when={mail.isError && messages().length === 0}>
        <PaneError
          title={t('teammateSidebar.mailFailed')}
          onRetry={() => mail.refetch()}
        />
      </Match>
      <Match when={messages().length === 0}>
        <PaneMessage
          title={t('teammateSidebar.mailEmpty')}
          description={t('teammateSidebar.mailEmptyDescription')}
        />
      </Match>
      <Match when={messages().length > 0}>
        <ul
          class="flex flex-col px-2 pb-3"
          aria-label={t('teammateSidebar.mail')}
        >
          <For each={messages()}>
            {(message) => (
              <li>
                <Item
                  size="sm"
                  role="button"
                  tabIndex={0}
                  data-press-surface
                  data-teammate-mail-row
                  class="items-start outline-none not-touch:hover:bg-hover focus-visible:outline-2 focus-visible:outline-accent touch:min-h-11"
                  onClick={() => props.onOpen(message.id)}
                  onKeyDown={(event) => {
                    if (event.key !== 'Enter' && event.key !== ' ') return;
                    event.preventDefault();
                    props.onOpen(message.id);
                  }}
                >
                  <Item.Icon>
                    <Show
                      when={message.direction === 'OUTBOUND'}
                      fallback={<EnvelopeIcon class="text-ink-muted" />}
                    >
                      <PaperPlaneIcon
                        aria-label={t('teammateSidebar.mailSent')}
                        class="text-ink-muted"
                      />
                    </Show>
                  </Item.Icon>
                  <Item.Content class="gap-0">
                    <div class="flex min-w-0 items-baseline gap-2">
                      <Item.Title class="min-w-0 flex-1 truncate font-normal">
                        {message.direction === 'OUTBOUND'
                          ? message.to.join(', ')
                          : message.from}
                      </Item.Title>
                      <span class="shrink-0 text-xs text-ink-muted tabular-nums">
                        {formatMailTime(message.at)}
                      </span>
                    </div>
                    <Item.Description class="truncate text-ink">
                      {message.subject || t('teammateSidebar.mailNoSubject')}
                    </Item.Description>
                    <Show when={message.preview}>
                      <Item.Description class="truncate text-xs">
                        {message.preview}
                      </Item.Description>
                    </Show>
                    <Show when={sendStatus(message)}>
                      {(status) => (
                        <Item.Description
                          data-teammate-mail-send-status
                          class="truncate text-xs text-ink-muted"
                        >
                          {status()}
                        </Item.Description>
                      )}
                    </Show>
                    <InjectionWarning message={message} />
                  </Item.Content>
                </Item>
              </li>
            )}
          </For>
          <Show when={mail.hasNextPage}>
            <li class="px-2 pt-1">
              <Button
                size="sm"
                variant="ghost"
                loading={mail.isFetchingNextPage}
                onClick={() => mail.fetchNextPage()}
              >
                {t('teammateSidebar.mailMore')}
              </Button>
            </li>
          </Show>
        </ul>
      </Match>
    </Switch>
  );
}

function MailMessage(props: { messageId: string; onBack: () => void }) {
  const message = useTeamAgentMailMessage(() => props.messageId);

  return (
    <div data-teammate-mail-message class="flex min-h-0 flex-col">
      <div class="px-2 pt-2">
        <Button size="sm" variant="ghost" onClick={() => props.onBack()}>
          <ArrowLeftIcon class="size-4" />
          {t('teammateSidebar.mailBack')}
        </Button>
      </div>
      <Switch>
        <Match when={message.isPending}>
          <PaneLoading rows={3} />
        </Match>
        <Match when={message.isError && !message.data}>
          <PaneError
            title={t('teammateSidebar.mailFailed')}
            onRetry={() => message.refetch()}
          />
        </Match>
        <Match when={message.data === null}>
          <PaneMessage title={t('teammateSidebar.mailGone')} />
        </Match>
        <Match when={message.data}>
          {(current) => (
            <article class="flex flex-col gap-3 px-4 pt-2 pb-4">
              <h3 class="text-base font-semibold text-ink">
                {current().subject || t('teammateSidebar.mailNoSubject')}
              </h3>
              <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
                <dt class="text-ink-muted">{t('teammateSidebar.mailFrom')}</dt>
                <dd class="min-w-0 break-all text-ink">{current().from}</dd>
                <dt class="text-ink-muted">{t('teammateSidebar.mailTo')}</dt>
                <dd class="min-w-0 break-all text-ink">
                  {current().to.join(', ')}
                </dd>
                <Show when={current().at}>
                  <dt class="sr-only">{t('teammateSidebar.mailDate')}</dt>
                  <dd class="col-span-2 text-ink-muted">
                    {formatMailTime(current().at)}
                  </dd>
                </Show>
                <Show when={sendStatus(current())}>
                  {(status) => (
                    <dd
                      data-teammate-mail-send-status
                      class="col-span-2 text-ink-muted"
                    >
                      {status()}
                    </dd>
                  )}
                </Show>
              </dl>
              <InjectionWarning message={current()} />
              <MailBody body={mailBody(current())} />
            </article>
          )}
        </Match>
      </Switch>
    </div>
  );
}
