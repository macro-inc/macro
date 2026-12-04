import { formatLocale, t } from '@app/lib/i18n';
import { Item } from '@ui';
import { type JSX, Match, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  Card,
  CardBody,
  CardFooter,
  CardHeader,
} from '../../agent-cards/components/kit/card';
import { KIND_ICONS } from '../../passwords/components/kind-icon';
import {
  type AgentRequestEvent,
  needKind,
  type RequestCardState,
} from '../core/request';

/** "Needs a login for example.com": what the agent asks for, and where. */
function needLabel(request: AgentRequestEvent): string {
  const host = request.host;
  if (!host) return t(`agentRequests.needs_${request.need}`);
  return t(`agentRequests.needs_${request.need}_for`, { host });
}

/** Short enough for a phone's one line: the time today, the day before. */
function when(value: string | null): string {
  if (!value) return '';
  const at = new Date(value);
  const today = new Date().toDateString() === at.toDateString();
  return new Intl.DateTimeFormat(
    formatLocale(),
    today
      ? { hour: 'numeric', minute: '2-digit' }
      : { month: 'short', day: 'numeric' }
  ).format(at);
}

/**
 * An agent's request in the timeline: who asks, for what, the agent's reason
 * as a quote, and one line of answers or outcome.
 *
 * The channel list measures a row once when it mounts, so every part has a
 * fixed height: the header is one line each for the agent and the request,
 * the reason is clamped to two lines and always takes two, and the last line
 * keeps the buttons' height (taller on touch, like them) in every state.
 * Nothing here ever shows a credential's value.
 */
export function RequestCard(props: {
  request: AgentRequestEvent;
  agentName: string;
  face: JSX.Element;
  state: RequestCardState;
  /** Names of who the agent asked, for a viewer who cannot answer. */
  waitingFor: string;
  /** The answering item's name, once answered and known to the viewer. */
  itemName: string | undefined;
  /** Who answered or declined. */
  answeredByName: string;
  /** The answers the viewer may give, while the request is open to them. */
  actions: JSX.Element;
}) {
  const open = () =>
    props.state.t === 'open' && props.state.canAnswer ? props.state : undefined;
  return (
    <Card
      width="standard"
      class="mobile:max-w-none"
      region={t('agentRequests.cardLabel', {
        agent: props.agentName,
        request: needLabel(props.request),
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
        kind={needLabel(props.request)}
        trailing={
          <Dynamic
            component={KIND_ICONS[needKind(props.request.need)]}
            aria-hidden="true"
            class="size-4 text-ink-muted"
          />
        }
      />
      <CardBody class="pb-2">
        <blockquote
          aria-label={t('agentRequests.purposeLabel')}
          class="line-clamp-2 h-10 border-l-2 border-edge pl-2.5 text-sm leading-5 text-ink-muted"
        >
          {props.request.purpose}
        </blockquote>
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
          <Match when={props.state.t === 'answered' ? props.state : undefined}>
            {(answered) => (
              <span class="truncate" data-request-outcome="shared">
                {t('agentRequests.shared', {
                  item: props.itemName ?? t('agentRequests.sharedItem'),
                  name: props.answeredByName,
                  when: when(answered().at),
                })}
              </span>
            )}
          </Match>
          <Match when={props.state.t === 'pending_review'}>
            <span class="truncate" data-request-outcome="pending_review">
              {t('agentRequests.pendingReview')}
            </span>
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
