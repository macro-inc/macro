import { t } from '@app/lib/i18n';
import { agentInitial } from '@core/user/agent-initial';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import type { ComputerOffer } from '@service-auth/computers';
import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import { Avatar, Button, Panel, TextField } from '@ui';
import { createEffect, createSignal, Match, on, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  ComputerOfferLine,
  ComputerOfferSkeleton,
} from '../computers/components/computer-offer-line';
import { FailureNotice } from '../computers/components/failure-notice';
import { formatQuote } from '../computers/core/computer-display';
import { noRoomStands } from '../computers/core/purchase-refusal';
import type { AddAgentState, AddRefusal } from '../core/team-agent-add';
import {
  addBlocker,
  MAX_AGENT_NAME_CHARS,
  teamAgentRequest,
} from '../core/team-agent-draft';

function refusalText(reason: AddRefusal): string {
  return match(reason)
    .with('invalid', () => t('teamAgents.invalid'))
    .with('not_enabled', () => t('teamAgents.notEnabled'))
    .with('on_trial', () => t('computers.trialBlocked'))
    .with('unavailable', () => t('teamAgents.computerUnavailable'))
    .with('in_progress', () => t('teamAgents.inviteInProgress'))
    .with('repository', () => t('teamAgents.repositoryFailed'))
    .with('unknown', () => t('teamAgents.failed'))
    .exhaustive();
}

/**
 * Add an agent teammate: a name, shown as its initial, and the computer it
 * runs on, priced the way Buy a computer prices it. The dialog stays open
 * while the agent is added and started, and every failure is shown here, with
 * the name kept. Add is always enabled: with no name it marks the
 * field and moves the caret there. Renders the dialog's body and footer.
 */
export function InviteAgentForm(props: {
  /** The computer on sale, with its price; `undefined` while loading. */
  offer: ComputerOffer | undefined;
  /** When the offer was last fetched, so a newer one ends a no-room refusal. */
  offerUpdatedAt: number;
  offerFailed: boolean;
  onRetryOffer: () => void;
  state: AddAgentState;
  purchaseKey: string;
  onCancel: () => void;
  onSubmit: (request: CreateTeamAgent) => void;
  /** Start a computer that didn't start again, with no new charge. */
  onRetryStart: (agent: TeamAgent) => void;
  /** The name changed after a refusal. */
  onEdit: () => void;
  /** Update card after a decline, with the name typed so it can come back. */
  onBilling: (name: string) => void;
  /** Where the form starts, e.g. the draft put aside to update the card. */
  initialName?: string;
}) {
  // A new invite starts named Macronaught, which the admin keeps or changes;
  // one put aside for Update card starts from what was typed.
  const [name, setName] = createSignal(
    props.initialName ?? t('teamAgents.defaultName')
  );
  // Add was pressed with no name: the field says it needs one.
  const [asked, setAsked] = createSignal(false);
  // Add was pressed with the computer sold out.
  const [computerAsked, setComputerAsked] = createSignal(false);
  let nameInput: HTMLInputElement | undefined;

  const adding = () => props.state.kind === 'adding';
  // No room when Add was pressed reads as sold out until the offer is read
  // again after the refusal.
  const noRoom = () => {
    const state = props.state;
    const refusedAt = state.kind === 'no_room' ? state.at : undefined;
    return noRoomStands(refusedAt, props.offerUpdatedAt);
  };
  const shown = () => {
    const offer = props.offer;
    if (!offer || !noRoom()) return offer;
    return { ...offer, soldOut: true };
  };
  const onSale = () => {
    const offer = shown();
    return offer && !offer.soldOut ? offer : undefined;
  };

  const draft = () => ({
    name: name(),
    computerOnSale: onSale() !== undefined,
    purchaseKey: props.purchaseKey,
  });
  const trimmedName = () => name().trim();
  // The same letter the agent's avatar shows once it is added; while the
  // field is cleared, the letter of the example name it shows.
  const initial = () =>
    agentInitial(trimmedName() || t('teamAgents.defaultName'));
  const tooLong = () => addBlocker(draft()) === 'name_too_long';
  const nameInvalid = () => tooLong() || (asked() && !trimmedName());

  const edit =
    <Value,>(set: (value: Value) => void) =>
    (value: Value) => {
      set(value);
      props.onEdit();
    };

  const price = () => {
    if (props.state.kind === 'not_started') return undefined;
    const offer = onSale();
    if (!offer || offer.quote.amount === 0) return undefined;
    return formatQuote(offer.quote);
  };

  const submitLabel = () => {
    const amount = price();
    return amount
      ? t('teamAgents.addPriced', { price: amount })
      : t('teamAgents.add');
  };

  const submit = () => {
    if (adding()) return;
    const state = props.state;
    if (state.kind === 'not_started') {
      props.onRetryStart(state.agent);
      return;
    }
    if (addBlocker(draft()) === 'name' || tooLong()) {
      setAsked(true);
      nameInput?.focus();
      return;
    }
    if (addBlocker(draft()) === 'computer') {
      // An offer still loading or failed to load says so already.
      if (shown()) {
        setComputerAsked(true);
        notice?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      }
      return;
    }
    const request = teamAgentRequest(draft());
    if (request) props.onSubmit(request);
  };

  // The notice sits below the computer; bring it into view and announce it, so
  // pressing Add never looks like nothing happened.
  let notice: HTMLDivElement | undefined;
  createEffect(
    on(
      () => props.state.kind,
      (kind) => {
        if (kind === 'editing' || kind === 'adding' || !notice) return;
        notice.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      }
    )
  );

  const nameField = (
    <TextField
      value={name()}
      onChange={edit(setName)}
      // Read-only, not disabled, so the name keeps its ink while adding.
      readOnly={adding()}
      validationState={nameInvalid() ? 'invalid' : 'valid'}
    >
      <div class="flex flex-col gap-1.5">
        <TextField.Label>{t('teamAgents.nameIt')}</TextField.Label>
        {/* The agent's picture is its name's first letter. */}
        <div class="flex items-center gap-3">
          <Avatar
            size="lg"
            class="shrink-0 bg-surface text-ink ring ring-edge-muted"
          >
            <Avatar.Fallback>{initial()}</Avatar.Fallback>
          </Avatar>
          <TextField.Input
            ref={nameInput}
            class="min-w-0 flex-1"
            placeholder={t('teamAgents.defaultName')}
            required
          />
        </div>
        <Show when={tooLong()}>
          <TextField.ErrorMessage>
            {t('teamAgents.tooLong', { count: MAX_AGENT_NAME_CHARS })}
          </TextField.ErrorMessage>
        </Show>
        <Show when={asked() && !trimmedName()}>
          <TextField.ErrorMessage>
            {t('teamAgents.nameRequired')}
          </TextField.ErrorMessage>
        </Show>
      </div>
    </TextField>
  );

  const computer = (
    <div class="flex flex-col gap-2">
      <div class="text-sm font-medium text-ink">
        {t('teamAgents.giveItAComputer')}
      </div>
      <Show
        when={shown()}
        fallback={
          <Show when={props.offerFailed} fallback={<ComputerOfferSkeleton />}>
            <div
              role="alert"
              class="flex flex-wrap items-center gap-2 text-sm text-ink-muted"
            >
              <span>{t('teamAgents.offerFailed')}</span>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() => props.onRetryOffer()}
              >
                {t('teamAgents.tryAgain')}
              </Button>
            </div>
          </Show>
        }
      >
        {(offer) => <ComputerOfferLine offer={offer()} />}
      </Show>
      {/* What Add charges for, before anything is bought. */}
      <Show when={onSale()}>
        {(offer) => (
          <p class="text-xs text-ink-muted">
            {offer().quote.amount === 0
              ? t('teamAgents.chargeIncluded')
              : t('teamAgents.chargeAdded', {
                  price: formatQuote(offer().quote),
                })}
          </p>
        )}
      </Show>
    </div>
  );

  const noticeArea = (
    <div
      ref={notice}
      data-add-agent-state={props.state.kind}
      // With nothing to say it takes no room, not a gap under the computer.
      class="flex flex-col gap-3 empty:hidden"
    >
      <Switch>
        <Match when={props.state.kind === 'declined'}>
          <FailureNotice
            actions={
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() => props.onBilling(name())}
              >
                {t('teamAgents.updateCard')}
              </Button>
            }
          >
            {t('teamAgents.declined')}
          </FailureNotice>
        </Match>
        <Match when={noRoom()}>
          <FailureNotice>{t('teamAgents.noRoom')}</FailureNotice>
        </Match>
        <Match when={props.state.kind === 'not_started'}>
          <FailureNotice>
            {t('teamAgents.notStarted', { name: trimmedName() })}
          </FailureNotice>
        </Match>
        <Match when={props.state.kind === 'refunded'}>
          <FailureNotice>
            {t('teamAgents.refunded', { name: trimmedName() })}
          </FailureNotice>
        </Match>
        <Match when={computerAsked() && shown() && !onSale()}>
          <FailureNotice>{t('teamAgents.soldOut')}</FailureNotice>
        </Match>
        <Match when={props.state.kind === 'refused' && props.state.reason}>
          {(reason) => <FailureNotice>{refusalText(reason())}</FailureNotice>}
        </Match>
      </Switch>
    </div>
  );

  return (
    <>
      <Panel.Body scroll>
        <div class="flex flex-col gap-5 px-5 py-5">
          {nameField}
          {computer}
          {noticeArea}
        </div>
      </Panel.Body>
      <Panel.Footer class="justify-end gap-2 px-5 py-3">
        <Button
          type="button"
          variant="ghost"
          class="shrink-0"
          disabled={adding()}
          onClick={() => props.onCancel()}
        >
          {t('common.cancel')}
        </Button>
        <Button
          type="button"
          variant="primary"
          class="min-w-0 max-w-full shrink"
          // Always pressable: with no name it marks the field instead. While
          // adding it keeps focus, so a phone sheet's focus trap doesn't move
          // it to the name field when a refusal arrives; `submit` ignores
          // presses meanwhile.
          aria-disabled={adding() || undefined}
          aria-busy={adding() || undefined}
          data-disabled={adding() ? '' : undefined}
          onClick={submit}
        >
          <Show
            when={adding()}
            fallback={
              <span class="flex min-w-0 items-baseline">
                <span class="shrink-0 whitespace-pre">{submitLabel()}</span>
              </span>
            }
          >
            <SpinnerIcon class="size-4 animate-spin" />
            {t('teamAgents.add')}
          </Show>
        </Button>
      </Panel.Footer>
    </>
  );
}
