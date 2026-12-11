import { t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import { useSettingsState } from '@core/constant/SettingsState';
import { getDisplayName, tryMacroId } from '@core/user';
import { useAccountManagersQuery } from '@queries/account-managers/account-managers';
import { Button, cn } from '@ui';
import { Show } from 'solid-js';
import { activeManagerGrant } from './core/grant-history';

/**
 * Says, wherever the viewer's account shows, that an agent is acting as them
 * right now (an active account manager grant), and opens Settings › Account
 * Managers to see or revoke it. `compact` is the rail's square button, the
 * agent's picture with the sentence as its label; otherwise a small pill.
 */
export function ManagedByIndicator(props: {
  compact?: boolean;
  class?: string;
}) {
  const grantsQuery = useAccountManagersQuery();
  const { openSettings } = useSettingsState();

  // Gate on success so a pending read never suspends the shell around it.
  const active = () =>
    activeManagerGrant(grantsQuery.isSuccess ? grantsQuery.data : undefined);

  return (
    <Show when={active()} keyed>
      {(grant) => {
        const label = () =>
          t('accountManager.managedBy', {
            name: getDisplayName(tryMacroId(grant.managerUserId)),
          });
        const open = () => openSettings('Account Managers');

        return (
          <Show
            when={props.compact}
            fallback={
              <Button
                variant="secondary"
                size="sm"
                class={cn('max-w-full gap-1.5 pl-1', props.class)}
                onClick={open}
              >
                <UserIcon
                  id={grant.managerUserId}
                  size="sm"
                  suppressClick
                  showTooltip={false}
                />
                <span class="truncate">{label()}</span>
              </Button>
            }
          >
            <Button
              aria-label={label()}
              variant="ghost"
              size="icon-md"
              class={cn('size-10 cursor-default rounded-xl', props.class)}
              tooltip={{ content: label(), placement: 'right' }}
              data-sidebar-next-item="account-manager"
              onClick={open}
            >
              <span class="pointer-events-none size-6">
                <UserIcon
                  id={grant.managerUserId}
                  size="fill"
                  suppressClick
                  showTooltip={false}
                />
              </span>
            </Button>
          </Show>
        );
      }}
    </Show>
  );
}
