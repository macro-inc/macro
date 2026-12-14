import { formatLocale, t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { toast } from '@core/component/Toast/Toast';
import { UserIcon } from '@core/component/UserIcon';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import {
  useSetAgentAccountManagementMutation,
  useSetTeamAccountManagersMutation,
  useTeamAccountManagersQuery,
} from '@queries/account-managers/account-managers';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AgentAccountManagement } from '@service-storage/generated/schemas/agentAccountManagement';
import { confirmDialog, ToggleSwitch } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { SettingsCard, SettingsRow, SettingsSection } from './primitives';

const nameOf = (userId: string) => getDisplayName(tryMacroId(userId));

/**
 * Team › General: whether agents may manage team members' accounts, which
 * members an agent manages now, and which agents may manage several accounts. Mount it for admins and owners only; the
 * server refuses anyone else. Turning it off ends every grant on the team, so
 * it asks first.
 */
export function TeamAccountManagers() {
  const team = useTeamAccountManagersQuery();
  const save = useSetTeamAccountManagersMutation();

  const setEnabled = async (enabled: boolean) => {
    if (save.isPending || enabled === team.data?.enabled) return;

    const saveIt = async () => {
      const operation = startUiOperation('team.account_managers.update', {
        attributes: { 'settings.enabled': enabled },
      });
      try {
        await operation.run(() => save.mutateAsync({ enabled }));
        return true;
      } catch {
        operation.finish('error');
        toast.failure(t('accountManager.teamSaveFailed'));
        return false;
      } finally {
        operation.afterPaint();
      }
    };

    if (enabled) {
      await saveIt();
      return;
    }

    await confirmDialog(
      {
        title: t('accountManager.teamTurnOffTitle'),
        body: t('accountManager.teamTurnOffBody'),
        confirmLabel: t('accountManager.teamTurnOff'),
        cancelLabel: t('accountManager.cancel'),
        tone: 'danger',
      },
      { save: saveIt }
    );
  };

  return (
    <SettingsSection
      title={t('accountManager.teamTitle')}
      target="Account managers"
    >
      <Switch>
        <Match when={team.isSuccess && team.data}>
          {(current) => (
            <>
              <SettingsCard>
                <SettingsRow
                  label={t('accountManager.teamAllow')}
                  description={t('accountManager.teamAllowDescription')}
                  hideDescriptionOnMobile
                >
                  <ToggleSwitch
                    size="md"
                    checked={current().enabled}
                    disabled={save.isPending}
                    aria-label={t('accountManager.teamAllow')}
                    onChange={(enabled) =>
                      fireAndForget(
                        setEnabled(enabled),
                        'team-account-managers'
                      )
                    }
                  />
                </SettingsRow>
              </SettingsCard>
              <SettingsCard>
                <Show
                  when={current().grants.length > 0}
                  fallback={
                    <div class="px-6 py-6 text-center text-sm text-ink-muted">
                      {t('accountManager.teamManagedEmpty')}
                    </div>
                  }
                >
                  <For each={current().grants}>
                    {(grant) => <ManagedAccountRow grant={grant} />}
                  </For>
                </Show>
              </SettingsCard>
              <Show when={(current().agents ?? []).length > 0}>
                <div class="px-1 pt-2 text-xs text-ink-muted">
                  {t('accountManager.teamAgentsDescription')}
                </div>
                <SettingsCard>
                  <For each={current().agents ?? []}>
                    {(agent) => <AgentAccountManagementRow agent={agent} />}
                  </For>
                </SettingsCard>
              </Show>
            </>
          )}
        </Match>
        <Match when={team.isError}>
          <SettingsCard>
            <div class="px-6 py-6 text-center text-sm text-ink-muted">
              {t('accountManager.teamLoadFailed')}
            </div>
          </SettingsCard>
        </Match>
      </Switch>
    </SettingsSection>
  );
}

/** A team member and the agent managing their account. */
function ManagedAccountRow(props: { grant: AccountManagerGrant }) {
  const detail = () => {
    const status =
      props.grant.status === 'active'
        ? t('accountManager.teamStatusActive')
        : t('accountManager.teamStatusApproved');
    if (!props.grant.lastUsedAt) return status;

    const lastUsed = t('accountManager.settingsLastUsed', {
      time: new Intl.DateTimeFormat(formatLocale(), {
        dateStyle: 'medium',
        timeStyle: 'short',
      }).format(new Date(props.grant.lastUsedAt)),
    });
    return `${status} · ${lastUsed}`;
  };

  return (
    <div class="flex min-h-14 items-center gap-3 px-6 py-3.5">
      <UserIcon id={props.grant.managedUserId} size="md" />
      <div class="min-w-0 flex-1">
        <div class="truncate text-sm text-ink">
          <span class="font-medium">{nameOf(props.grant.managedUserId)}</span>{' '}
          <span class="text-ink-muted">
            {t('accountManager.teamManagedBy', {
              name: nameOf(props.grant.managerUserId),
            })}
          </span>
        </div>
        <div class="mt-0.5 text-xs text-ink-extra-muted">{detail()}</div>
      </div>
      <UserIcon id={props.grant.managerUserId} size="md" />
    </div>
  );
}

/**
 * One agent teammate's multiple account management switch. Off (the
 * default), the agent manages one account and can't be managed; the server
 * refuses turning it off while the agent uses more, and says what to revoke.
 */
function AgentAccountManagementRow(props: { agent: AgentAccountManagement }) {
  const save = useSetAgentAccountManagementMutation();
  const name = () => nameOf(props.agent.agentUserId);

  const usage = () =>
    [
      props.agent.managedAccounts > 0 &&
        t('accountManager.teamAgentManages', {
          count: props.agent.managedAccounts,
        }),
      props.agent.managers > 0 &&
        t('accountManager.teamAgentManagedBy', {
          count: props.agent.managers,
        }),
    ]
      .filter(Boolean)
      .join(' · ');

  const setMultiple = async (enabled: boolean) => {
    if (save.isPending || enabled === props.agent.multipleAccountManagement)
      return;
    const operation = startUiOperation('team.account_managers.agent_update', {
      attributes: { 'settings.enabled': enabled },
    });
    try {
      await operation.run(() =>
        save.mutateAsync({
          agentId: props.agent.agentUserId,
          multipleAccountManagement: enabled,
        })
      );
    } catch (error) {
      operation.finish('error');
      // A 409 says which grants to revoke first.
      const inUse =
        error instanceof ThrownResultError &&
        error.errors.find((e) => e.status === 409);
      toast.failure(
        inUse ? inUse.message : t('accountManager.teamAgentSaveFailed')
      );
    } finally {
      operation.afterPaint();
    }
  };

  return (
    <SettingsRow
      label={
        <span class="flex items-center gap-2">
          <UserIcon id={props.agent.agentUserId} size="sm" />
          <span class="truncate">{name()}</span>
        </span>
      }
      description={
        <>
          {t('accountManager.teamAgentMultipleDescription', { name: name() })}
          <Show when={usage()}>
            <span class="block text-ink-extra-muted">{usage()}</span>
          </Show>
        </>
      }
      target={t('accountManager.teamAgentMultiple')}
      hideDescriptionOnMobile
    >
      <ToggleSwitch
        size="md"
        checked={props.agent.multipleAccountManagement}
        disabled={save.isPending}
        aria-label={`${t('accountManager.teamAgentMultiple')}: ${name()}`}
        onChange={(enabled) =>
          fireAndForget(setMultiple(enabled), 'agent-account-management')
        }
      />
    </SettingsRow>
  );
}
