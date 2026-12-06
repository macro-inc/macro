import { t } from '@app/lib/i18n';
import { Item } from '@ui';
import { type JSX, Match, Show, Switch } from 'solid-js';
import {
  Card,
  CardBody,
  CardFooter,
  CardHeader,
} from '../../agent-cards/components/kit/card';
import type { ApprovalCardState } from '../core/approval';
import type { ApprovalRequestEvent } from '../core/request';
import { shortTime } from './short-time';

/**
 * An agent asking approval in the timeline: who asks, what makes it risky,
 * the question as a quote, the agent's screenshot of what it is about to do,
 * and one line of answers or outcome.
 *
 * The channel list measures a row once when it mounts, so every part has a
 * fixed height: the question always takes two lines, the screenshot's frame
 * is a fixed height whenever the request has one (its size is frozen with the
 * request, so the frame never waits for the image), and the last line keeps
 * the buttons' height in every state.
 */
export function ApprovalCard(props: {
  request: ApprovalRequestEvent;
  agentName: string;
  face: JSX.Element;
  state: ApprovalCardState;
  /** Names of who the agent asked, for a viewer who cannot answer. */
  waitingFor: string;
  /** Who approved or declined. */
  answeredByName: string;
  /** The screenshot's address, when the request has one. */
  screenshotUrl: string | undefined;
  /** The answers the viewer may give, while the request is open to them. */
  actions: JSX.Element;
}) {
  const open = () =>
    props.state.t === 'open' && props.state.canAnswer ? props.state : undefined;
  const danger = () => t(`agentRequests.danger_${props.request.danger}`);
  return (
    <Card
      width="standard"
      class="mobile:max-w-none"
      region={t('agentRequests.cardLabel', {
        agent: props.agentName,
        request: t('agentRequests.asksApproval'),
      })}
      busy={props.state.t === 'loading'}
      data-agent-card="agent-request"
    >
      <CardHeader
        media={
          <Item.Media class="size-8 shrink-0 overflow-hidden rounded-full">
            {props.face}
          </Item.Media>
        }
        title={props.agentName}
        kind={t('agentRequests.asksApproval')}
        trailing={
          <span
            data-approval-danger={props.request.danger}
            class="shrink-0 truncate rounded-full bg-failure-bg px-2 py-0.5 text-xs font-medium text-failure-ink"
          >
            {danger()}
          </span>
        }
      />
      <CardBody class="flex flex-col gap-2 pb-2">
        <blockquote
          aria-label={t('agentRequests.questionLabel')}
          class="line-clamp-2 h-10 border-l-2 border-edge pl-2.5 text-sm leading-5 text-ink-muted"
        >
          {props.request.purpose}
        </blockquote>
        <Show when={props.request.screenshot}>
          {(shot) => (
            <div
              data-approval-screenshot
              class="flex h-40 items-center justify-center overflow-hidden rounded-lg bg-ink/5"
            >
              <Show when={props.screenshotUrl}>
                {(url) => (
                  <img
                    src={url()}
                    width={shot().width}
                    height={shot().height}
                    alt={t('agentRequests.screenshotLabel')}
                    loading="lazy"
                    decoding="async"
                    class="h-full w-auto max-w-full object-contain"
                  />
                )}
              </Show>
            </div>
          )}
        </Show>
      </CardBody>
      <CardFooter
        line
        class="h-12 flex-nowrap justify-start gap-2 py-0 text-xs text-ink-muted touch:h-14"
      >
        <Switch>
          <Match when={open()}>{props.actions}</Match>
          <Match when={props.state.t === 'open'}>
            <span class="truncate">{props.waitingFor}</span>
          </Match>
          <Match when={props.state.t === 'approved' ? props.state : undefined}>
            {(approved) => (
              <span class="truncate" data-request-outcome="approved">
                {t('agentRequests.approved', {
                  name: props.answeredByName,
                  when: shortTime(approved().at),
                })}
              </span>
            )}
          </Match>
          <Match when={props.state.t === 'declined'}>
            <span class="truncate" data-request-outcome="declined">
              {t('agentRequests.declined', { name: props.answeredByName })}
            </span>
          </Match>
          <Match when={props.state.t === 'expired'}>
            <span class="truncate" data-request-outcome="expired">
              {t('agentRequests.expired')}
            </span>
          </Match>
          <Match when={props.state.t === 'unavailable'}>
            <span class="truncate">{t('agentRequests.unavailable')}</span>
          </Match>
        </Switch>
      </CardFooter>
    </Card>
  );
}
