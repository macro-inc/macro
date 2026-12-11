import {
  accessEndsAt,
  isLapsedAccess,
  isRenewable,
} from '@app/features/account-manager/access-expiry';
import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import {
  useAccountManagersQuery,
  useRenewAccountManagerGrantMutation,
  useRevokeAccountManagerGrantMutation,
} from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import { Button, Dialog, Panel } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { SettingsRowsSkeleton } from './components/settings-skeletons';
import { SettingsCard, SettingsPage } from './primitives';

const managerName = (grant: AccountManagerGrant) =>
  getDisplayName(tryMacroId(grant.managerUserId));

export function AccountManagers() {
  const grantsQuery = useAccountManagersQuery();
  const revoke = useRevokeAccountManagerGrantMutation();
  const renew = useRenewAccountManagerGrantMutation();
  const [pending, setPending] = createSignal<AccountManagerGrant | null>(null);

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
                  <div class="flex min-h-14 items-center gap-3 px-6 py-3.5">
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-sm font-medium text-ink">
                        {managerName(grant)}
                      </div>
                      <div class="mt-0.5 text-xs text-ink-extra-muted">
                        {grantDetail(grant)}
                      </div>
                      <Show when={grantExpiry(grant)}>
                        {(expiry) => (
                          <div
                            class={
                              isLapsedAccess(grant)
                                ? 'mt-0.5 text-xs text-alert-ink'
                                : 'mt-0.5 text-xs text-ink-extra-muted'
                            }
                          >
                            {expiry()}
                          </div>
                        )}
                      </Show>
                    </div>
                    <Show when={isRenewable(grant)}>
                      <Button
                        variant={isLapsedAccess(grant) ? 'secondary' : 'ghost'}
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
                  </div>
                )}
              </For>
            </Show>
          </Show>
        </Show>
      </SettingsCard>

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
  if (grant.status === 'approved') {
    return t('accountManager.settingsAwaitingClaim');
  }

  if (grant.lastUsedAt) {
    return t('accountManager.settingsLastUsed', {
      time: formatTime(grant.lastUsedAt),
    });
  }

  if (grant.claimedAt) {
    return t('accountManager.settingsGranted', {
      time: formatTime(grant.claimedAt),
    });
  }

  return t('accountManager.settingsNeverUsed');
}
