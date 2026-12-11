import { formatLocale, t } from '@app/lib/i18n';
import { CredentialField } from '@channel/Bots/CredentialField';
import { useUserId } from '@core/context/user';
import { getDisplayName, getShownEmail, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useAccountManagerGrantQuery,
  useClaimAccountManagerTokenMutation,
  useRenewAccountManagerGrantMutation,
  useRespondToAccountManagerRequestMutation,
  useRevokeAccountManagerGrantMutation,
} from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AccountManagerProfile } from '@service-storage/generated/schemas/accountManagerProfile';
import type { AccountManagerScope } from '@service-storage/generated/schemas/accountManagerScope';
import { Button, Dialog, Panel } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show, Suspense } from 'solid-js';
import { match, P } from 'ts-pattern';
import { accessEndsAt, isLapsedAccess, isRenewable } from './access-expiry';
import { AccountManagerCardFrame } from './account-manager-card-frame';
import { ScopeDialog } from './scope-dialog';
import { scopeSummary } from './scopes';

/**
 * The card for one account manager request: what happened to it, and what the
 * viewer can do next. Its own Suspense keeps the frame on screen while the grant
 * loads; without it, reading the query suspends the whole message.
 */
export function AccountManagerCard(props: { grantId: string }) {
  const grantQuery = useAccountManagerGrantQuery(() => props.grantId);

  return (
    <AccountManagerCardFrame>
      <Suspense
        fallback={<Skeleton.Section label={t('common.loading')} count={3} />}
      >
        <Show
          when={grantQuery.data}
          fallback={
            <Show when={grantQuery.isError}>
              <span class="text-sm text-ink-muted">
                {t('accountManager.cardUnavailable')}
              </span>
            </Show>
          }
        >
          {(grant) => <GrantContent grant={grant()} />}
        </Show>
      </Suspense>
    </AccountManagerCardFrame>
  );
}

function GrantContent(props: { grant: AccountManagerGrant }) {
  const userId = useUserId();
  const [confirming, setConfirming] = createSignal(false);
  const [token, setToken] = createSignal<string>();
  const [failed, setFailed] = createSignal(false);
  const respond = useRespondToAccountManagerRequestMutation();
  const claim = useClaimAccountManagerTokenMutation();
  const revoke = useRevokeAccountManagerGrantMutation();
  const renew = useRenewAccountManagerGrantMutation();

  const isManager = () => userId() === props.grant.managerUserId;
  const otherName = () => {
    const other = isManager()
      ? props.grant.managedUserId
      : props.grant.managerUserId;
    return getDisplayName(tryMacroId(other));
  };
  // Only the person deciding about a manager needs to tell who it is.
  const managerProfile = () =>
    isManager() ? undefined : (props.grant.managerProfile ?? undefined);
  // An agent teammate's address is its mailbox's, read with its name; its
  // account's own address is a placeholder never shown.
  const managerAddress = () =>
    getShownEmail(tryMacroId(props.grant.managerUserId));
  const askedByViewer = () =>
    props.grant.requestedBy === (isManager() ? 'manager' : 'managed');
  const formatDate = (at: string | null | undefined) =>
    at
      ? new Intl.DateTimeFormat(formatLocale(), { dateStyle: 'medium' }).format(
          new Date(at)
        )
      : undefined;
  const expiryDate = () => formatDate(props.grant.expiresAt);
  const accessUntil = () => formatDate(accessEndsAt(props.grant));
  const lapsed = () => isLapsedAccess(props.grant);
  const busy = () =>
    respond.isPending || claim.isPending || revoke.isPending || renew.isPending;

  const title = () => {
    const name = otherName();
    return match([props.grant.status, askedByViewer(), isManager()] as const)
      .with(['pending', true, true], () =>
        t('accountManager.cardOwnRequestManager', { name })
      )
      .with(['pending', true, false], () =>
        t('accountManager.cardOwnRequestManaged', { name })
      )
      .with(['pending', false, true], () =>
        t('accountManager.cardTitleManager', { name })
      )
      .with(['pending', false, false], () =>
        t('accountManager.cardTitleManaged', { name })
      )
      .with(['approved', P._, true], () =>
        t('accountManager.cardApprovedManager', { name })
      )
      .with(['approved', P._, false], () =>
        t('accountManager.cardApprovedManaged', { name })
      )
      .with(['active', P._, true], () =>
        t('accountManager.cardActiveManager', { name })
      )
      .with(['active', P._, false], () =>
        t('accountManager.cardActiveManaged', { name })
      )
      .with(['declined', P._, P._], () => t('accountManager.cardDeclined'))
      .with(['revoked', P._, P._], () => t('accountManager.cardRevoked'))
      .with(['expired', P._, true], () =>
        lapsed()
          ? t('accountManager.cardAccessExpiredManager', { name })
          : t('accountManager.cardExpired')
      )
      .with(['expired', P._, false], () =>
        lapsed()
          ? t('accountManager.cardAccessExpiredManaged', { name })
          : t('accountManager.cardExpired')
      )
      .exhaustive(() => t('accountManager.cardUnavailable'));
  };

  const run = async (action: () => Promise<unknown>) => {
    setFailed(false);
    try {
      await action();
    } catch {
      setFailed(true);
    }
  };

  // The managed person chooses the scopes; a manager approving a person's
  // request takes the ones asked for, which the server would hold it to.
  const approve = (scopes: AccountManagerScope[]) =>
    run(async () => {
      await respond.mutateAsync({
        id: props.grant.id,
        decision: 'approve',
        ...(isManager() ? {} : { scopes }),
      });
      setConfirming(false);
    });

  const reveal = () =>
    run(async () => {
      const claimed = await claim.mutateAsync({ id: props.grant.id });
      setToken(claimed.token);
    });

  return (
    <>
      <span class="truncate text-sm font-medium text-ink">{title()}</span>
      <Show when={managerProfile()}>
        {(profile) => (
          <ManagerIdentityLine profile={profile()} address={managerAddress()} />
        )}
      </Show>
      <span class="flex items-center gap-1">
        <Show when={failed()}>
          <span class="truncate text-xs text-alert-ink">
            {t('accountManager.actionFailed')}
          </span>
        </Show>
        <Show when={props.grant.status === 'pending'}>
          <span class="min-w-0 flex-1 truncate text-xs text-ink-muted">
            {t('accountManager.cardScopesRequested', {
              scopes: scopeSummary(props.grant.scopes),
            })}
          </span>
        </Show>
        <Show when={props.grant.status === 'pending' && !askedByViewer()}>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy()}
            onClick={() => setConfirming(true)}
          >
            {t('accountManager.approve')}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={busy()}
            onClick={() =>
              run(() =>
                respond.mutateAsync({
                  id: props.grant.id,
                  decision: 'decline',
                })
              )
            }
          >
            {t('accountManager.decline')}
          </Button>
        </Show>
        <Show when={props.grant.status === 'pending' && askedByViewer()}>
          <Button
            size="sm"
            variant="ghost"
            disabled={busy()}
            onClick={() =>
              run(() => revoke.mutateAsync({ id: props.grant.id }))
            }
          >
            {t('accountManager.withdraw')}
          </Button>
        </Show>
        <Show when={props.grant.status === 'approved' && isManager()}>
          <Button
            size="sm"
            variant="secondary"
            disabled={busy()}
            onClick={reveal}
          >
            {t('accountManager.revealToken')}
          </Button>
        </Show>
        <Show when={props.grant.status === 'active'}>
          <span class="min-w-0 truncate text-xs text-ink-muted">
            {t('accountManager.cardScopes', {
              scopes: scopeSummary(props.grant.scopes),
            })}
          </span>
        </Show>
        <Show when={accessUntil()}>
          {(date) => (
            <span class="truncate text-xs text-ink-muted">
              {t('accountManager.cardFullAccess', { date: date() })}
            </span>
          )}
        </Show>
        <Show when={lapsed() && isManager()}>
          <span class="truncate text-xs text-ink-muted">
            {t('accountManager.cardAccessExpiredHint')}
          </span>
        </Show>
        <Show when={!isManager() && isRenewable(props.grant)}>
          <Button
            size="sm"
            variant={lapsed() ? 'secondary' : 'ghost'}
            disabled={busy()}
            onClick={() => run(() => renew.mutateAsync({ id: props.grant.id }))}
          >
            {t('accountManager.renew')}
          </Button>
        </Show>
        <Show when={props.grant.status === 'approved' && expiryDate()}>
          {(date) => (
            <span class="truncate text-xs text-ink-muted">
              {t('accountManager.cardExpires', { date: date() })}
            </span>
          )}
        </Show>
      </span>

      <Show when={confirming()}>
        <ScopeDialog
          title={t('accountManager.confirmTitle')}
          description={
            isManager()
              ? t('accountManager.confirmManager', { name: otherName() })
              : t('accountManager.confirmManaged', { name: otherName() })
          }
          details={
            <Show when={managerProfile()}>
              {(profile) => (
                <ManagerIdentityDetails
                  profile={profile()}
                  address={managerAddress()}
                />
              )}
            </Show>
          }
          initial={props.grant.scopes}
          readOnly={isManager()}
          confirmLabel={t('accountManager.approve')}
          pending={busy()}
          failed={failed()}
          onConfirm={(scopes) =>
            fireAndForget(approve(scopes), 'account-manager.card')
          }
          onClose={() => setConfirming(false)}
        />
      </Show>

      <Dialog
        open={token() !== undefined}
        onOpenChange={(open) => !open && setToken(undefined)}
      >
        <Panel depth={2} class="rounded-xl text-ink">
          <Panel.Header class="gap-1 px-2">
            <Dialog.Title as="span" class="m-0 p-0 text-sm font-medium">
              {t('accountManager.tokenTitle')}
            </Dialog.Title>
          </Panel.Header>
          <Panel.Body class="flex flex-col gap-3 p-3">
            <CredentialField
              label={t('accountManager.tokenLabel')}
              value={token() ?? ''}
              help={t('accountManager.tokenHelp')}
            />
            <div class="rounded-lg border border-alert/30 bg-alert-bg px-3 py-2.5 text-xs text-alert-ink">
              {t('accountManager.tokenWarning')}
            </div>
            <div class="flex justify-end pt-2">
              <Button
                variant="secondary"
                size="sm"
                onClick={() => setToken(undefined)}
              >
                {t('accountManager.done')}
              </Button>
            </div>
          </Panel.Body>
        </Panel>
      </Dialog>
    </>
  );
}

function creatorName(profile: AccountManagerProfile): string | undefined {
  const creator = profile.createdByUserId;
  return creator ? getDisplayName(tryMacroId(creator)) : undefined;
}

/**
 * Who the agent is, in one line under the card's title: its address, its team
 * and who created it, which an account that only borrowed the display name
 * can't fake.
 */
type IdentityProps = {
  profile: AccountManagerProfile;
  /** The agent's mailbox address, once it has one. */
  address: string | undefined;
};

function ManagerIdentityLine(props: IdentityProps) {
  const parts = () => {
    const creator = creatorName(props.profile);
    return [
      ...(props.address ? [props.address] : []),
      t('accountManager.identityTeam', { team: props.profile.teamName }),
      ...(creator
        ? [t('accountManager.identityCreatedBy', { name: creator })]
        : []),
    ].join(' · ');
  };

  return (
    <span
      class="truncate text-xs text-ink-muted"
      data-account-manager-identity
      title={parts()}
    >
      {parts()}
    </span>
  );
}

/** The same facts, one per row, in the approval confirmation. */
function ManagerIdentityDetails(props: IdentityProps) {
  return (
    <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg border border-edge-muted px-3 py-2 text-xs">
      <Show when={props.address}>
        {(address) => (
          <>
            <dt class="text-ink-muted">
              {t('accountManager.identityAddress')}
            </dt>
            <dd class="wrap-anywhere text-ink">{address()}</dd>
          </>
        )}
      </Show>
      <dt class="text-ink-muted">{t('accountManager.identityTeamLabel')}</dt>
      <dd class="wrap-anywhere text-ink">{props.profile.teamName}</dd>
      <dt class="text-ink-muted">{t('accountManager.identityCreatorLabel')}</dt>
      <dd class="wrap-anywhere text-ink">
        {creatorName(props.profile) ?? t('accountManager.identityCreatorGone')}
      </dd>
    </dl>
  );
}
