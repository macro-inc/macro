import {
  accessEndsAt,
  isLapsedAccess,
  isRenewable,
} from '@app/features/account-manager/access-expiry';
import { AccountManagerActivity } from '@app/features/account-manager/account-manager-activity';
import {
  grantEndedBy,
  type PastGrant,
  pastGrants,
} from '@app/features/account-manager/core/grant-history';
import { EditScopesDialog } from '@app/features/account-manager/edit-scopes-dialog';
import { scopeSummary } from '@app/features/account-manager/scopes';
import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { UserIcon } from '@core/component/UserIcon';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import {
  useAccountManagerHistoryQuery,
  useAccountManagersQuery,
  useRenewAccountManagerGrantMutation,
  useRevokeAccountManagerGrantMutation,
} from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import { Button, Dialog, Panel } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { SettingsRowsSkeleton } from './components/settings-skeletons';
import { SettingsCard, SettingsPage, SettingsSection } from './primitives';

const nameOf = (managerUserId: string | null) =>
  managerUserId
    ? getDisplayName(tryMacroId(managerUserId))
    : t('accountManager.deletedAgent');

const managerName = (grant: AccountManagerGrant) => nameOf(grant.managerUserId);

export function AccountManagers() {
  const grantsQuery = useAccountManagersQuery();
  const revoke = useRevokeAccountManagerGrantMutation();
  const renew = useRenewAccountManagerGrantMutation();
  const [pending, setPending] = createSignal<AccountManagerGrant | null>(null);
  const [editing, setEditing] = createSignal<AccountManagerGrant>();

  const grants = () => grantsQuery.data ?? [];

  const confirmRevoke = async () => {
    const grant = pending();
    if (!grant) return;

    try {
      await revoke.mutateAsync({ id: grant.id });
      setPending(null);
    } catch {
      toast.failure(t('accountManager.revokeFailed'));
    }
  };

  const renewGrant = async (grant: AccountManagerGrant) => {
    try {
      await renew.mutateAsync({ id: grant.id });
    } catch {
      toast.failure(t('accountManager.renewFailed'));
    }
  };

  return (
    <SettingsPage
      title={t('accountManager.settingsTitle')}
      description={t('accountManager.settingsDescription')}
    >
      <SettingsCard>
        <Show
          when={!grantsQuery.isLoading}
          fallback={
            <SettingsRowsSkeleton
              label={t('accountManager.settingsTitle')}
              leading="avatar"
            />
          }
        >
          <Show
            when={!grantsQuery.isError}
            fallback={
              <div class="px-6 py-8 text-center text-sm text-ink-muted">
                {t('accountManager.settingsLoadFailed')}
              </div>
            }
          >
            <Show
              when={grants().length > 0}
              fallback={
                <div class="px-6 py-8 text-center text-sm text-ink-muted">
                  {t('accountManager.settingsEmpty')}
                </div>
              }
            >
              <For each={grants()}>
                {(grant) => (
                  <GrantRow
                    grantId={grant.id}
                    managerUserId={grant.managerUserId}
                    scopes={scopeSummary(grant.scopes)}
                    detail={grantDetail(grant)}
                    expiry={grantExpiry(grant)}
                    lapsed={isLapsedAccess(grant)}
                    action={
                      <>
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => setEditing(grant)}
                        >
                          {t('accountManager.editAccess')}
                        </Button>
                        <Show when={isRenewable(grant)}>
                          <Button
                            variant={
                              isLapsedAccess(grant) ? 'secondary' : 'ghost'
                            }
                            size="sm"
                            disabled={renew.isPending}
                            onClick={() =>
                              fireAndForget(
                                renewGrant(grant),
                                'account-manager.renew'
                              )
                            }
                          >
                            {t('accountManager.renew')}
                          </Button>
                        </Show>
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={() => setPending(grant)}
                        >
                          {t('accountManager.revoke')}
                        </Button>
                      </>
                    }
                  />
                )}
              </For>
            </Show>
          </Show>
        </Show>
      </SettingsCard>

      <Show when={editing()}>
        {(grant) => (
          <EditScopesDialog
            grant={grant()}
            managerName={managerName(grant())}
            onClose={() => setEditing(undefined)}
          />
        )}
      </Show>
      <PastAccess current={grants()} />

      <Dialog
        open={pending() !== null}
        onOpenChange={(open) => !open && !revoke.isPending && setPending(null)}
      >
        <Panel depth={2} class="rounded-xl text-ink">
          <Panel.Header class="gap-1 px-2">
            <Dialog.CloseButton
              as={Button}
              variant="ghost"
              size="icon-sm"
              disabled={revoke.isPending}
            >
              <XIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
            </Dialog.CloseButton>
            <Dialog.Title as="span" class="m-0 p-0 text-sm font-medium">
              {t('accountManager.revokeTitle')}
            </Dialog.Title>
          </Panel.Header>
          <Panel.Body class="flex flex-col gap-3 p-3">
            <Show when={pending()}>
              {(grant) => (
                <p class="wrap-anywhere text-sm text-ink-muted">
                  {t('accountManager.revokeConfirm', {
                    name: managerName(grant()),
                  })}
                </p>
              )}
            </Show>
            <div class="flex justify-end gap-1 pt-2">
              <Button
                variant="ghost"
                disabled={revoke.isPending}
                onClick={() => setPending(null)}
              >
                {t('accountManager.cancel')}
              </Button>
              <Button
                variant="danger"
                disabled={revoke.isPending}
                onClick={confirmRevoke}
              >
                {t('accountManager.revoke')}
              </Button>
            </div>
          </Panel.Body>
        </Panel>
      </Dialog>
    </SettingsPage>
  );
}

function formatTime(timestamp: string) {
  return new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(timestamp));
}

function formatDate(timestamp: string) {
  return new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
  }).format(new Date(timestamp));
}

function grantExpiry(grant: AccountManagerGrant) {
  if (isLapsedAccess(grant)) return t('accountManager.settingsExpired');

  const endsAt = accessEndsAt(grant);
  if (!endsAt) return undefined;
  return t('accountManager.settingsExpires', {
    date: new Intl.DateTimeFormat(formatLocale(), {
      dateStyle: 'medium',
    }).format(new Date(endsAt)),
  });
}

function grantDetail(grant: AccountManagerGrant) {
  // Only grants approved before approval activated them at once are still
  // `approved`: their agent never started.
  if (grant.status === 'approved') {
    return t('accountManager.settingsAwaitingStart', {
      name: managerName(grant),
    });
  }

  if (grant.lastUsedAt) {
    return t('accountManager.settingsLastUsed', {
      time: formatTime(grant.lastUsedAt),
    });
  }

  // `claimedAt` is when the grant became active.
  if (grant.claimedAt) {
    return t('accountManager.settingsGranted', {
      date: formatDate(grant.claimedAt),
    });
  }

  return t('accountManager.settingsNeverUsed');
}

/**
 * One grant in either list: the agent's picture and name, a muted line about
 * its state, an optional action, and its activity behind a toggle.
 */
function GrantRow(props: {
  grantId: string;
  managerUserId: string | null;
  /** What the grant reaches, for a grant that is still open. */
  scopes?: string;
  detail: string;
  /** When access ends; shown in the alert color once it has lapsed. */
  expiry?: string;
  lapsed?: boolean;
  action?: JSX.Element;
}) {
  const [showActivity, setShowActivity] = createSignal(false);

  return (
    <div class="flex flex-col px-6 py-3.5">
      <div class="flex min-h-7 items-center gap-3">
        <Show
          when={props.managerUserId}
          fallback={<div class="size-6 shrink-0 rounded-full bg-ink/10" />}
        >
          {(id) => <UserIcon id={id()} size="md" />}
        </Show>
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm font-medium text-ink">
            {nameOf(props.managerUserId)}
          </div>
          <Show when={props.scopes}>
            {(scopes) => (
              <div class="mt-0.5 text-xs text-ink-muted">{scopes()}</div>
            )}
          </Show>
          <div class="mt-0.5 text-xs text-ink-extra-muted">{props.detail}</div>
          <Show when={props.expiry}>
            {(expiry) => (
              <div
                class={
                  props.lapsed
                    ? 'mt-0.5 text-xs text-alert-ink'
                    : 'mt-0.5 text-xs text-ink-extra-muted'
                }
              >
                {expiry()}
              </div>
            )}
          </Show>
        </div>
        <Button
          variant="ghost"
          size="sm"
          aria-expanded={showActivity()}
          onClick={() => setShowActivity((open) => !open)}
        >
          {showActivity()
            ? t('accountManager.activityHide')
            : t('accountManager.activityShow')}
        </Button>
        {props.action}
      </div>
      <Show when={showActivity()}>
        <div class="pl-9">
          <AccountManagerActivity grantId={props.grantId} />
        </div>
      </Show>
    </div>
  );
}

/** Grants that no longer give access, from the account's grant history. */
function PastAccess(props: { current: AccountManagerGrant[] }) {
  const history = useAccountManagerHistoryQuery();
  const past = () =>
    pastGrants(
      history.data?.pages.flatMap((page) => page.events) ?? [],
      props.current
    );

  return (
    <SettingsSection title={t('accountManager.pastTitle')} target="Past access">
      <SettingsCard>
        <Show
          when={!history.isPending}
          fallback={
            <SettingsRowsSkeleton
              label={t('accountManager.pastTitle')}
              leading="avatar"
            />
          }
        >
          <Show
            when={past().length > 0}
            fallback={
              <div class="px-6 py-8 text-center text-sm text-ink-muted">
                {history.isError
                  ? t('accountManager.pastLoadFailed')
                  : t('accountManager.pastEmpty')}
              </div>
            }
          >
            <For each={past()}>
              {(grant) => (
                <GrantRow
                  grantId={grant.grantId}
                  managerUserId={grant.managerUserId}
                  detail={endingDetail(grant)}
                />
              )}
            </For>
          </Show>
          <Show when={history.hasNextPage}>
            <div class="px-6 py-2">
              <Button
                variant="ghost"
                size="sm"
                loading={history.isFetchingNextPage}
                disabled={history.isFetchingNextPage}
                onClick={() =>
                  fireAndForget(
                    history.fetchNextPage(),
                    'account-manager-history'
                  )
                }
              >
                {t('accountManager.loadMore')}
              </Button>
            </div>
          </Show>
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}

/** How a past grant ended, by whom, and when. */
function endingDetail(grant: PastGrant) {
  const time = formatTime(grant.ending.occurredAt);
  const by = grantEndedBy(grant.ending);

  return match(grant.ending.kind)
    .with('revoked', () =>
      match(by)
        .with('you', () => t('accountManager.endedRevokedByYou', { time }))
        .with('agent', () => t('accountManager.endedRevokedByAgent', { time }))
        .with('automatically', () =>
          t('accountManager.endedRevokedAutomatically', { time })
        )
        .with('other', () => t('accountManager.endedRevoked', { time }))
        .exhaustive()
    )
    .with('declined', () =>
      match(by)
        .with('you', () => t('accountManager.endedDeclinedByYou', { time }))
        .with('agent', () => t('accountManager.endedDeclinedByAgent', { time }))
        .with('automatically', 'other', () =>
          t('accountManager.endedDeclined', { time })
        )
        .exhaustive()
    )
    .with('expired', () => t('accountManager.endedExpired', { time }))
    .with('replaced', () => t('accountManager.endedReplaced', { time }))
    .exhaustive();
}
