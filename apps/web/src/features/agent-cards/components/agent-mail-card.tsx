import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { type JSX, Match, Switch } from 'solid-js';
import type { AgentMailSnapshot } from '../core/agent-mail';
import { Card, CardBody, CardHeader, CardStatusLine } from './kit/card';
import { Skeleton } from './kit/parts';
import {
  MailAttachments,
  MailExcerpt,
  MailMedia,
  MailSkeletonBody,
  mailTime,
  namesLine,
} from './mail-parts';

/** What an agent mail card can show. */
export type AgentMailCardState =
  | { kind: 'loading' }
  | { kind: 'loaded'; snapshot: AgentMailSnapshot }
  /** Gone, malformed, or not this viewer's to read: no content at all. */
  | { kind: 'unavailable' }
  | { kind: 'failed'; onRetry: () => void };

// Loading and loaded share one height, so the email arriving moves nothing.
const MAIL_CARD_HEIGHT = 'min-h-48';

/**
 * An email from an agent teammate's own mailbox, as the agent posted it: a
 * snapshot, never the live message. It names the mailbox it came from and,
 * once loaded, who wrote to whom, when, its opening and its attachments.
 */
export function AgentMailCardView(props: {
  state: AgentMailCardState;
  /** The agent teammate whose mailbox it is, when the card knows it. */
  agentName?: string;
  /** `CardActions`, shown once the email loads. */
  actions?: JSX.Element;
}) {
  const mailbox = () =>
    props.agentName
      ? t('agentCards.agentMailbox', { agent: props.agentName })
      : t('agentCards.agentMailboxUnnamed');
  const neutralTitle = () =>
    props.agentName
      ? t('agentCards.mailUnavailable', { agent: props.agentName })
      : t('agentCards.mailUnavailableUnnamed');

  return (
    <Card
      width="standard"
      placement="message"
      muted={props.state.kind === 'unavailable'}
      busy={props.state.kind === 'loading'}
      class={
        props.state.kind === 'loading' || props.state.kind === 'loaded'
          ? MAIL_CARD_HEIGHT
          : undefined
      }
      data-agent-card="agent-mail"
    >
      <Switch>
        <Match when={props.state.kind === 'loading'}>
          <CardHeader
            media={<MailMedia />}
            title={<Skeleton width="48%" height="12px" />}
            kind={mailbox()}
          />
          <CardBody>
            <MailSkeletonBody />
          </CardBody>
          <span class="sr-only" role="status">
            {t('agentCards.loadingEmail')}
          </span>
        </Match>
        <Match
          when={
            props.state.kind === 'loaded' ? props.state.snapshot : undefined
          }
        >
          {(snapshot) => (
            <>
              <CardHeader
                media={<MailMedia />}
                title={snapshot().subject || t('agentCards.noSubject')}
                kind={mailbox()}
                meta={
                  snapshot().date
                    ? mailTime(snapshot().date as Date)
                    : undefined
                }
              />
              <CardBody>
                <p class="truncate text-xs text-ink-subtle" data-card-people>
                  {t('agentCards.mailFromTo', {
                    from: snapshot().from,
                    to: namesLine(snapshot().to),
                  })}
                </p>
                <MailExcerpt text={snapshot().excerpt} />
                <MailAttachments count={snapshot().attachmentCount} />
              </CardBody>
              {props.actions}
            </>
          )}
        </Match>
        <Match when={props.state.kind === 'unavailable'}>
          <CardHeader media={<MailMedia />} title={neutralTitle()} />
        </Match>
        <Match
          when={props.state.kind === 'failed' ? props.state.onRetry : undefined}
        >
          {(retry) => (
            <>
              <CardHeader media={<MailMedia />} title={neutralTitle()} />
              <div class="flex items-center gap-2 px-3 pb-3">
                <CardStatusLine class="flex-1 p-0">
                  {t('agentCards.mailFailed')}
                </CardStatusLine>
                <Button
                  size="sm"
                  variant="secondary"
                  data-card-action="retry"
                  onClick={() => retry()()}
                >
                  {t('agentCards.retry')}
                </Button>
              </div>
            </>
          )}
        </Match>
      </Switch>
    </Card>
  );
}
