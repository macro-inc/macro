import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import UserGearIcon from '@icon/system/regular/user-gear.svg';
import {
  useAccountManagerPairQuery,
  useRequestAccountManagerMutation,
  useRespondToAccountManagerRequestMutation,
  useRevokeAccountManagerGrantMutation,
} from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import { Button, ConfirmDialog, Item } from '@ui';
import { createSignal, type JSX, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { ScopeDialog } from './scope-dialog';
import { scopeSummary } from './scopes';

/** What the row offers, from the newest grant between the viewer and the agent. */
type RowState =
  | { kind: 'none' }
  | { kind: 'asked'; grant: AccountManagerGrant }
  | { kind: 'asking'; grant: AccountManagerGrant }
  | { kind: 'approved'; grant: AccountManagerGrant }
  | { kind: 'active'; grant: AccountManagerGrant };

/** The confirmation open over the row. */
type Confirming = 'request' | 'approve' | 'revoke';

function rowState(grant: AccountManagerGrant | null | undefined): RowState {
  if (!grant) return { kind: 'none' };
  return match(grant.status)
    .returnType<RowState>()
    .with('pending', () =>
      grant.requestedBy === 'managed'
        ? { kind: 'asked', grant }
        : { kind: 'asking', grant }
    )
    .with('approved', () => ({ kind: 'approved', grant }))
    .with('active', () => ({ kind: 'active', grant }))
    .with('declined', 'revoked', 'expired', () => ({ kind: 'none' }))
    .exhaustive(() => ({ kind: 'none' }));
}

/**
 * The account manager between the viewer and an agent, as one quiet row in
 * the agent's Access pane: whether it may act as the viewer, with the one or
 * two actions that state allows. It stands in for the DM's account manager
 * button and request cards in a teammate's DM.
 */
export function AccountManagerAccessRow(props: {
  agentUserId: string;
  agentName: string;
}) {
  const pair = useAccountManagerPairQuery(() => props.agentUserId);
  const request = useRequestAccountManagerMutation();
  const respond = useRespondToAccountManagerRequestMutation();
  const revoke = useRevokeAccountManagerGrantMutation();
  const [confirming, setConfirming] = createSignal<Confirming>();
  const [failed, setFailed] = createSignal(false);

  // Cached answers stay on screen through a failed reread.
  const loaded = () => (pair.isPending ? undefined : pair.data);
  const state = () => rowState(loaded()?.grant);
  const busy = () => request.isPending || respond.isPending || revoke.isPending;
  const name = () => props.agentName;

  const run = async (action: () => Promise<unknown>) => {
    setFailed(false);
    try {
      await action();
      setConfirming(undefined);
    } catch {
      setFailed(true);
    }
  };
  const grantId = () => {
    const current = state();
    return current.kind === 'none' ? undefined : current.grant.id;
  };
  const askingGrant = () => {
    const current = state();
    return current.kind === 'asking' ? current.grant : undefined;
  };
  const scopes = (): string | undefined => {
    const current = state();
    if (current.kind === 'none') return undefined;

    const summary = scopeSummary(current.grant.scopes);
    return current.kind === 'asked' || current.kind === 'asking'
      ? t('accountManager.cardScopesRequested', { scopes: summary })
      : t('accountManager.cardScopes', { scopes: summary });
  };
  const perform = (action: () => Promise<unknown>) =>
    fireAndForget(run(action), 'account-manager.row');
  const withGrant = (action: (id: string) => Promise<unknown>) => {
    const id = grantId();
    if (id) perform(() => action(id));
  };

  const detail = (): string =>
    match(state())
      .with({ kind: 'none' }, () => t('accountManager.rowNone'))
      .with({ kind: 'asked' }, () =>
        t('accountManager.cardOwnRequestManaged', { name: name() })
      )
      .with({ kind: 'asking' }, () =>
        t('accountManager.cardTitleManaged', { name: name() })
      )
      .with({ kind: 'approved' }, () =>
        t('accountManager.cardApprovedManaged', { name: name() })
      )
      .with({ kind: 'active' }, () =>
        t('accountManager.cardActiveManaged', { name: name() })
      )
      .exhaustive();

  return (
    <Show when={loaded()}>
      <li data-account-manager-row={state().kind}>
        <Item size="sm" class="flex-wrap">
          <Item.Icon>
            <UserGearIcon class="text-ink-muted" />
          </Item.Icon>
          <Item.Content class="gap-0">
            <Item.Title class="font-normal">
              {t('accountManager.requestAction')}
            </Item.Title>
            <Item.Description
              class={
                state().kind === 'asking'
                  ? 'text-xs text-accent-ink'
                  : 'text-xs'
              }
            >
              {detail()}
            </Item.Description>
            <Show when={scopes()}>
              {(text) => (
                <Item.Description class="text-xs">{text()}</Item.Description>
              )}
            </Show>
            <Show when={failed()}>
              <Item.Description role="alert" class="text-xs text-failure-ink">
                {t('accountManager.actionFailed')}
              </Item.Description>
            </Show>
          </Item.Content>
          <Item.Actions class="ml-auto flex-wrap justify-end">
            <Switch>
              <Match when={state().kind === 'none'}>
                <RowButton
                  disabled={busy()}
                  onClick={() => setConfirming('request')}
                >
                  {t('accountManager.request')}
                </RowButton>
              </Match>
              <Match when={state().kind === 'asked'}>
                <RowButton
                  quiet
                  disabled={busy()}
                  onClick={() => withGrant((id) => revoke.mutateAsync({ id }))}
                >
                  {t('accountManager.withdraw')}
                </RowButton>
              </Match>
              <Match when={state().kind === 'asking'}>
                <RowButton
                  disabled={busy()}
                  onClick={() => setConfirming('approve')}
                >
                  {t('accountManager.approve')}
                </RowButton>
                <RowButton
                  quiet
                  disabled={busy()}
                  onClick={() =>
                    withGrant((id) =>
                      respond.mutateAsync({ id, decision: 'decline' })
                    )
                  }
                >
                  {t('accountManager.decline')}
                </RowButton>
              </Match>
              <Match
                when={state().kind === 'approved' || state().kind === 'active'}
              >
                <RowButton
                  quiet
                  disabled={busy()}
                  onClick={() => setConfirming('revoke')}
                >
                  {t('accountManager.revoke')}
                </RowButton>
              </Match>
            </Switch>
          </Item.Actions>
        </Item>
        <ConfirmDialog
          open={confirming() === 'request'}
          onOpenChange={(open) => !open && setConfirming(undefined)}
          title={t('accountManager.requestDialogTitle')}
          body={t('accountManager.askToBeManagedWarning', { name: name() })}
          confirmLabel={t('accountManager.askToBeManaged', { name: name() })}
          cancelLabel={t('accountManager.cancel')}
          pending={busy()}
          onConfirm={() =>
            perform(() =>
              request.mutateAsync({
                counterpartyId: props.agentUserId,
                callerRole: 'managed',
              })
            )
          }
        />
        <Show when={confirming() === 'approve' && askingGrant()}>
          {(grant) => (
            <ScopeDialog
              title={t('accountManager.confirmTitle')}
              description={t('accountManager.confirmManaged', { name: name() })}
              initial={grant().scopes}
              confirmLabel={t('accountManager.approve')}
              pending={busy()}
              failed={failed()}
              onConfirm={(scopes) =>
                withGrant((id) =>
                  respond.mutateAsync({ id, decision: 'approve', scopes })
                )
              }
              onClose={() => setConfirming(undefined)}
            />
          )}
        </Show>
        <ConfirmDialog
          open={confirming() === 'revoke'}
          onOpenChange={(open) => !open && setConfirming(undefined)}
          title={t('accountManager.revokeTitle')}
          body={t('accountManager.revokeConfirm', { name: name() })}
          confirmLabel={t('accountManager.revoke')}
          cancelLabel={t('accountManager.cancel')}
          tone="danger"
          pending={busy()}
          onConfirm={() => withGrant((id) => revoke.mutateAsync({ id }))}
        />
      </li>
    </Show>
  );
}

function RowButton(props: {
  quiet?: boolean;
  disabled: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  return (
    <Button
      size="sm"
      variant={props.quiet ? 'ghost' : 'secondary'}
      disabled={props.disabled}
      onClick={() => props.onClick()}
    >
      {props.children}
    </Button>
  );
}
