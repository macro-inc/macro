import { t } from '@app/lib/i18n';
import { agentInitial } from '@core/user/agent-initial';
import type { PaymentCard, SizeOffer } from '@service-auth/computers';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { Avatar, Button, Card } from '@ui';
import { type JSX, Match, Show, Switch } from 'solid-js';
import { cardBrandName } from '../core/pricing';

/** The computer the agent gets, and what the Confirm step knows of it. */
export type ConfirmComputer =
  | { kind: 'loading' }
  | { kind: 'failed'; retry: () => void }
  | { kind: 'ready'; offer: Pick<SizeOffer, 'vcpus' | 'memoryGb' | 'diskGb'> }
  | { kind: 'none' };

function cardText(card: PaymentCard): string {
  const brand = cardBrandName(card.brand);
  return brand
    ? t('agentCreator.card', { brand, last4: card.last4 })
    : t('agentCreator.cardUnnamed', { last4: card.last4 });
}

/**
 * The Confirm step: who is being added, its one computer, what it costs as
 * it works, and the card it is charged to, with Update card. `notice` is
 * what Add last answered, under the card.
 */
export function ConfirmStep(props: {
  name: string;
  computer: ConfirmComputer;
  /** The computer's price per awake minute, formatted. */
  perMinute: string;
  /** The team's card; `null` with none on file, `undefined` while loading. */
  card: PaymentCard | null | undefined;
  onUpdateCard: () => void;
  notice?: JSX.Element;
}) {
  return (
    <div class="flex flex-col gap-5">
      <Card variant="raised">
        <Card.Body class="flex items-center gap-3">
          <Avatar
            size="lg"
            class="shrink-0 bg-surface text-ink ring ring-edge-muted"
          >
            <Avatar.Fallback>{agentInitial(props.name.trim())}</Avatar.Fallback>
          </Avatar>
          <div class="min-w-0 text-base font-medium text-ink wrap-anywhere">
            {props.name.trim()}
          </div>
        </Card.Body>
      </Card>

      <section class="flex flex-col gap-1">
        <div class="flex flex-wrap items-baseline justify-between gap-x-3">
          <h3 class="text-sm font-medium text-ink">
            {t('agentCreator.computer')}
          </h3>
          <span class="text-xs text-ink-muted">
            {t('agentCreator.computerWhileAwake')}
          </span>
        </div>
        <Switch>
          <Match when={props.computer.kind === 'loading'}>
            <ListSkeleton.Bar class="h-4 w-48" />
          </Match>
          <Match
            when={props.computer.kind === 'failed' ? props.computer : undefined}
          >
            {(failed) => (
              <div
                role="alert"
                class="flex flex-wrap items-center gap-2 text-sm text-ink-muted"
              >
                <span>{t('agentCreator.computerFailed')}</span>
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => failed().retry()}
                >
                  {t('agentCreator.tryAgain')}
                </Button>
              </div>
            )}
          </Match>
          <Match
            when={props.computer.kind === 'ready' ? props.computer : undefined}
          >
            {(ready) => (
              <p class="text-sm text-ink-muted">
                {t('agentCreator.computerSpecs', {
                  vcpus: ready().offer.vcpus,
                  memory: ready().offer.memoryGb,
                  disk: ready().offer.diskGb,
                })}
                {' · '}
                {t('agentCreator.computerOnlyIt', { name: props.name.trim() })}
              </p>
            )}
          </Match>
          <Match when={props.computer.kind === 'none'}>
            <p class="text-sm text-ink-muted">{t('agentCreator.noComputer')}</p>
          </Match>
        </Switch>
      </section>

      <Card variant="raised">
        <Card.Body class="flex flex-col gap-2 text-sm">
          <div class="flex items-baseline justify-between gap-3">
            <span class="text-ink">{t('agentCreator.modelUsage')}</span>
            <span class="text-right text-ink">
              {t('agentCreator.modelUsagePrice')}
            </span>
          </div>
          <div class="flex items-baseline justify-between gap-3">
            <span class="text-ink">{t('agentCreator.computerUsage')}</span>
            <span class="text-right text-ink tabular-nums">
              {t('agentCreator.computerUsagePrice', {
                price: props.perMinute,
              })}
            </span>
          </div>
          <p class="text-xs text-ink-muted">
            {t('agentCreator.payAsItWorksDetail')}
          </p>
        </Card.Body>
        <Card.Footer>
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="text-xs font-medium text-ink-muted">
              {t('agentCreator.payWith')}
            </span>
            <Switch>
              <Match when={props.card === undefined}>
                <ListSkeleton.Bar class="h-4 w-32" />
              </Match>
              <Match when={props.card}>
                {(card) => (
                  <span data-agent-card class="text-sm text-ink">
                    {cardText(card())}
                  </span>
                )}
              </Match>
              <Match when={props.card === null}>
                <span data-agent-card class="text-sm text-ink-muted">
                  {t('agentCreator.noCard')}
                </span>
              </Match>
            </Switch>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => props.onUpdateCard()}
          >
            {t('agentCreator.updateCard')}
          </Button>
        </Card.Footer>
      </Card>

      <Show when={props.notice}>{props.notice}</Show>

      <p class="text-xs text-ink-muted">{t('agentCreator.worksOnItsOwn')}</p>
    </div>
  );
}
