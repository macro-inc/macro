import { t } from '@app/lib/i18n';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import type { ComputerOffer } from '@service-auth/computers';
import { ActionDialogShell, Button, Input } from '@ui';
import {
  createSignal,
  createUniqueId,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { formatQuote, type OfferFailure } from '../core/computer-display';
import {
  ComputerOfferLine,
  ComputerOfferSkeleton,
} from './computer-offer-line';
import { FailureNotice } from './failure-notice';

/**
 * Why the offer could not load, in place of the computer. The remedy is in
 * the footer, so the alert carries only the message.
 */
function OfferFailureNotice(props: { failure: OfferFailure }) {
  return <FailureNotice>{props.failure.message}</FailureNotice>;
}

/**
 * Guided setup's first step: see the computer and its exact price, and name
 * it, before it is added to the subscription. Without `offer` it shows the
 * offer loading, or `failure` and its remedy.
 */
export function ComputerPurchaseStep(props: {
  /** Guided setup's step header, above the title. */
  header?: JSX.Element;
  /** Unset while the offer loads or could not load. */
  offer: ComputerOffer | undefined;
  failure?: OfferFailure;
  /** A retry of the offer is in flight. */
  retrying: boolean;
  /** Prefilled, editable: "Maya's Agent Box". */
  defaultName: string;
  pending: boolean;
  error?: string;
  /** The card was declined: Update card beside the notice, Try again on Buy. */
  declined?: boolean;
  /** No host had room when Buy was pressed; it reads as sold out. */
  noRoom?: boolean;
  /** Under Buy: what happens after it. */
  headsUp: string;
  /** The name changed, so an earlier refusal no longer applies. */
  onEdit?: () => void;
  onClose: () => void;
  onRetry: () => void;
  onBilling: () => void;
  onConfirm: (name: string | undefined) => void;
}) {
  const nameId = createUniqueId();
  const [name, setNameValue] = createSignal(props.defaultName);
  const setName = (value: string) => {
    setNameValue(value);
    props.onEdit?.();
  };
  // A purchase refused for room reads as sold out until the offer reloads.
  const shown = () => {
    const offer = props.offer;
    if (!offer || !props.noRoom) return offer;
    return { ...offer, soldOut: true };
  };
  const onSale = () => {
    const offer = shown();
    return offer && !offer.soldOut ? offer : undefined;
  };
  // No host can run one: there is nothing to name, price or buy.
  const soldOut = () => props.offer?.soldOut === true;

  const buyLabel = () => {
    const chosen = onSale();
    if (!chosen) return t('computers.buy');
    if (chosen.quote.amount === 0) return t('settingsBilling.buyIncluded');
    const price = formatQuote(chosen.quote);
    if (props.declined) return t('computers.tryAgainPriced', { price });
    return t('settingsBilling.buyPriced', { price });
  };

  const confirm = () => {
    if (props.pending || !onSale()) return;
    const trimmed = name().trim();
    props.onConfirm(trimmed.length > 0 ? trimmed : undefined);
  };

  return (
    <>
      <ActionDialogShell.Body>
        {props.header}
        <ActionDialogShell.Header>
          <ActionDialogShell.Title>
            {t('computers.buyTitle')}
          </ActionDialogShell.Title>
          <ActionDialogShell.Description>
            {t('computers.getComputerLine')}
          </ActionDialogShell.Description>
        </ActionDialogShell.Header>

        <Switch fallback={<ComputerOfferSkeleton />}>
          <Match when={props.failure}>
            {(failure) => <OfferFailureNotice failure={failure()} />}
          </Match>
          <Match when={soldOut()}>
            <div
              role="status"
              class="flex flex-col gap-1 rounded-lg border border-edge-muted p-4"
            >
              <p class="text-sm text-ink">{t('computers.soldOutTitle')}</p>
              <p class="text-sm text-ink-muted text-pretty">
                {t('computers.soldOutReason')}
              </p>
            </div>
          </Match>
          <Match when={shown()}>
            {(offer) => (
              <>
                <ComputerOfferLine offer={offer()} />

                <div class="flex flex-col gap-2">
                  <label for={nameId} class="text-sm leading-5 text-ink-muted">
                    {t('computers.name')}
                  </label>
                  <Input
                    id={nameId}
                    type="text"
                    value={name()}
                    maxLength={64}
                    disabled={props.pending}
                    onInput={(event) => setName(event.currentTarget.value)}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') confirm();
                    }}
                  />
                </div>

                {/* The price is on the computer and on Buy; one line says how it bills. */}
                <p class="text-xs text-ink-muted">
                  {t('settingsBilling.proration')}
                </p>

                <Switch>
                  <Match when={props.declined}>
                    <FailureNotice
                      actions={
                        <Button
                          type="button"
                          variant="secondary"
                          size="sm"
                          onClick={props.onBilling}
                        >
                          {t('computers.updateCard')}
                        </Button>
                      }
                    >
                      {t('computers.declined')}
                    </FailureNotice>
                  </Match>
                  <Match when={props.noRoom}>
                    <FailureNotice>{t('computers.noRoom')}</FailureNotice>
                  </Match>
                  <Match when={props.error}>
                    {(error) => (
                      <p role="alert" class="text-sm text-failure">
                        {error()}
                      </p>
                    )}
                  </Match>
                </Switch>
              </>
            )}
          </Match>
        </Switch>
      </ActionDialogShell.Body>

      <ActionDialogShell.Footer>
        <Button
          type="button"
          variant="ghost"
          disabled={props.pending}
          onClick={props.onClose}
        >
          {props.failure || soldOut() ? t('common.close') : t('common.cancel')}
        </Button>
        <Switch
          fallback={
            <Button
              type="button"
              variant="primary"
              disabled={props.pending || !onSale()}
              onClick={confirm}
            >
              <Show when={props.pending} fallback={buyLabel()}>
                <SpinnerIcon class="size-4 animate-spin" />
                {t('computers.gettingIt')}
              </Show>
            </Button>
          }
        >
          <Match when={props.failure?.remedy === 'billing'}>
            <Button type="button" variant="primary" onClick={props.onBilling}>
              {t('computers.trialBillingAction')}
            </Button>
          </Match>
          <Match when={props.failure?.remedy === 'retry'}>
            <Button
              type="button"
              variant="primary"
              disabled={props.retrying}
              onClick={props.onRetry}
            >
              {t('computers.retry')}
            </Button>
          </Match>
          <Match when={props.failure?.remedy === 'none'}>{null}</Match>
          <Match when={soldOut()}>{null}</Match>
        </Switch>
        <Show when={!props.failure && !soldOut()}>
          <p
            role={props.pending ? 'status' : undefined}
            class="basis-full text-right text-xs text-ink-muted text-pretty"
          >
            <Switch fallback={props.headsUp}>
              <Match when={!props.offer}>
                {t('computers.buyAfterOfferLoads')}
              </Match>
              {/* The button says it is getting the computer. */}
              <Match when={props.pending}>{null}</Match>
              <Match when={props.declined}>
                {t('computers.declinedCaption')}
              </Match>
            </Switch>
          </p>
        </Show>
      </ActionDialogShell.Footer>
    </>
  );
}
