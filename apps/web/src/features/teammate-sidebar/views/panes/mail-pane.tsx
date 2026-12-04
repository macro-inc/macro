import { formatLocale, t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import EnvelopeIcon from '@icon/system/regular/envelope-simple.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import {
  useTeamAgentMailboxQuery,
  useTeamAgentMailMessageQuery,
  useTeamAgentMailQuery,
} from '@queries/team-agents/oversight';
import type { TeamAgentMailboxFailure } from '@service-auth/generated/schemas/teamAgentMailboxFailure';
import type {
  TeamAgent,
  TeamAgentMail,
  TeamAgentMailSummary,
} from '@service-auth/team-agents';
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
    .with('mailbox_limit', () => t('teammateSidebar.mailFailureLimit'))
    .with('provider_unavailable', () =>
      t('teammateSidebar.mailFailureUnavailable')
    )
    .with('rejected', () => t('teammateSidebar.mailFailureRejected'))
    .with('key_refused', () => t('teammateSidebar.mailFailureKey'))
    .with('teammates_off', () => t('teammateSidebar.mailFailureOff'))
    .with('internal', () => t('teammateSidebar.mailFailureInternal'))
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
  const agentUserId = () => props.agent.userId;
  const mailbox = useTeamAgentMailboxQuery(agentUserId);
  // Read alongside the address, not after it: one round trip, not two.
  const mail = useTeamAgentMailQuery(agentUserId);
  const [openId, setOpenId] = createSignal<string>();
  const address = () => (mailbox.isSuccess ? mailbox.data.address : undefined);
  const failedSetup = () => {
    const setup = mailbox.isSuccess ? mailbox.data.setup : undefined;
    return setup?.state === 'failed' ? setup : undefined;
  };

  return (
    <div data-teammate-mail class="flex min-h-0 flex-1 flex-col">
      <Switch>
        <Match when={mailbox.isPending}>
          <PaneLoading rows={3} />
        </Match>
        <Match
          when={
            mailbox.isError &&
            thrownResultErrorHasCode(mailbox.error, 'FORBIDDEN')
          }
        >
          <PaneMessage title={t('teammateSidebar.adminsOnly')} />
        </Match>
        <Match when={mailbox.isError}>
          <PaneError
            title={t('teammateSidebar.mailFailed')}
            onRetry={() => mailbox.refetch()}
          />
        </Match>
        <Match when={!address() && failedSetup()}>
          {(failed) => (
            <PaneMessage
              title={t('teammateSidebar.mailSetupFailed', {
                name: props.agent.name,
              })}
              description={t('teammateSidebar.mailSetupRetry', {
                reason: failureReason(failed().reason),
                when: retryWhen(failed().retry_at, new Date(), formatLocale()),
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
          {(current) => (
            <>
              <PaneHeading title={t('teammateSidebar.mail')} />
              <div class="flex items-center gap-2 px-4 pb-3">
                <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span class="text-xs text-ink-muted">
                    {t('teammateSidebar.mailAddress')}
                  </span>
                  <MailAddress address={current()} />
                </div>
                <CopyButton
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('teammateSidebar.copyAddress')}
                  tooltip={t('teammateSidebar.copyAddress')}
                  icon={<CopyIcon class="size-4" />}
                  onClick={() => navigator.clipboard.writeText(current())}
                />
              </div>
              <Show when={mailbox.isSuccess && mailbox.data.notice}>
                {(notice) => (
                  <p class="px-4 pb-3 text-xs text-ink-muted">{notice()}</p>
                )}
              </Show>
              {/* The address stays on top while a message is open. */}
              <Show
                when={openId()}
                fallback={<MailList mail={mail} onOpen={setOpenId} />}
              >
                {(messageId) => (
                  <MailMessage
                    agentUserId={agentUserId()}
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
  mail: ReturnType<typeof useTeamAgentMailQuery>;
  onOpen: (messageId: string) => void;
}) {
  const mail = props.mail;
  const messages = (): TeamAgentMailSummary[] =>
    mail.isPending
      ? []
      : (mail.data?.pages ?? []).flatMap((page) => page.messages);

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
                      when={message.direction === 'outbound'}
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
                        {message.direction === 'outbound'
                          ? message.to.join(', ')
                          : message.from}
                      </Item.Title>
                      <span class="shrink-0 text-xs text-ink-muted tabular-nums">
                        {formatMailTime(message.createdAt)}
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

function MailMessage(props: {
  agentUserId: string;
  messageId: string;
  onBack: () => void;
}) {
  const message = useTeamAgentMailMessageQuery(
    () => props.agentUserId,
    () => props.messageId
  );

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
        <Match when={message.isError}>
          <PaneError
            title={t('teammateSidebar.mailFailed')}
            onRetry={() => message.refetch()}
          />
        </Match>
        <Match when={message.isSuccess && message.data}>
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
                <Show when={current().createdAt}>
                  <dt class="sr-only">{t('teammateSidebar.mailDate')}</dt>
                  <dd class="col-span-2 text-ink-muted">
                    {formatMailTime(current().createdAt)}
                  </dd>
                </Show>
              </dl>
              <MailBody body={mailBody(current())} />
            </article>
          )}
        </Match>
      </Switch>
    </div>
  );
}
