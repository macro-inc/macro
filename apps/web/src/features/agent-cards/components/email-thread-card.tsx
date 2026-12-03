import { t } from '@app/lib/i18n';
import { type JSX, Match, Switch } from 'solid-js';
import type { EmailThreadSummary } from '../core/email-thread';
import { Card, CardBody, CardHeader } from './kit/card';
import { Skeleton } from './kit/parts';
import {
  MailExcerpt,
  MailMedia,
  MailSkeletonBody,
  mailTime,
  namesLine,
} from './mail-parts';

/** What an email thread card can show the viewer. */
export type EmailThreadCardState =
  | { kind: 'loading' }
  | { kind: 'loaded'; summary: EmailThreadSummary }
  /** No access, or gone: the card names only its kind. */
  | { kind: 'unavailable' };

/**
 * An email thread in a message: its subject, who is on it, when it last
 * moved, and its newest message's opening, with the viewer's actions. A
 * viewer without access sees only that it is an email thread. Posting the
 * card shares nothing: the thread stays with whoever already has it.
 */
export function EmailThreadCardView(props: {
  state: EmailThreadCardState;
  /** `CardActions`, shown once the thread loads. */
  actions?: JSX.Element;
}) {
  return (
    <Card
      width="standard"
      placement="message"
      muted={props.state.kind === 'unavailable'}
      busy={props.state.kind === 'loading'}
      data-agent-card="email-thread"
    >
      <Switch>
        <Match when={props.state.kind === 'loading'}>
          <CardHeader
            media={<MailMedia />}
            title={<Skeleton width="48%" height="12px" />}
            kind={t('agentCards.emailThread')}
          />
          <CardBody>
            <MailSkeletonBody />
          </CardBody>
        </Match>
        <Match
          when={props.state.kind === 'loaded' ? props.state.summary : undefined}
        >
          {(summary) => (
            <>
              <CardHeader
                media={<MailMedia />}
                title={summary().subject || t('agentCards.noSubject')}
                kind={t('agentCards.emailThread')}
                meta={
                  summary().lastMessageAt
                    ? mailTime(summary().lastMessageAt as Date)
                    : undefined
                }
              />
              <CardBody>
                <p class="truncate text-xs text-ink-subtle" data-card-people>
                  {namesLine(summary().participants)}
                </p>
                <MailExcerpt text={summary().excerpt} />
              </CardBody>
              {props.actions}
            </>
          )}
        </Match>
        <Match when={props.state.kind === 'unavailable'}>
          <CardHeader
            media={<MailMedia />}
            title={t('agentCards.emailThread')}
            kind={t('agentCards.emailThreadUnavailable')}
          />
        </Match>
      </Switch>
    </Card>
  );
}
