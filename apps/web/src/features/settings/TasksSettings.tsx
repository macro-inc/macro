import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery, usePatchTeamMutation } from '@queries/team/teams';
import { Button, ToggleSwitch } from '@ui';
import { Match, Switch } from 'solid-js';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from './primitives';
import { isTeamAdminOrOwner } from './teamMemberPermissions';

export function TasksSettings() {
  return (
    <SettingsPage title={t('settingsNav.tabTasks')}>
      <TaskCompletionSettings />
    </SettingsPage>
  );
}

function TaskCompletionSettings() {
  const userId = useUserId();
  const teamQuery = useCurrentTeamQuery();
  const save = usePatchTeamMutation();
  usePending('settings.tasks.team', () => teamQuery.isLoading);

  const team = () => (queryReadyGate(teamQuery) ? teamQuery.data : undefined);
  const canManage = () =>
    isTeamAdminOrOwner(
      team()?.members.find((member) => member.user_id === userId())?.role
    );

  const setPreventBlockedCompletion = (enabled: boolean) => {
    const current = team();
    if (!current || !canManage() || save.isPending) return;
    if (enabled === current.team.prevent_completing_blocked_tasks) return;

    save.mutate({
      teamId: current.team.id,
      request: { prevent_completing_blocked_tasks: enabled },
    });
  };

  return (
    <SettingsSection
      title={t('settingsTasks.completion')}
      target="Prevent completing blocked tasks"
      description={t('settingsTasks.teamScope')}
    >
      <SettingsCard>
        <Switch fallback={<SettingsRow label={t('settingsTasks.noTeam')} />}>
          <Match when={team()}>
            {(current) => (
              <SettingsRow
                label={t('settingsTasks.preventCompletingBlockedTasks')}
                description={
                  canManage() ? undefined : t('settingsTasks.adminsOnly')
                }
              >
                <ToggleSwitch
                  size="md"
                  checked={current().team.prevent_completing_blocked_tasks}
                  disabled={!canManage() || save.isPending}
                  onChange={setPreventBlockedCompletion}
                  aria-label={t('settingsTasks.preventCompletingBlockedTasks')}
                />
              </SettingsRow>
            )}
          </Match>
          <Match when={teamQuery.isPending}>
            <SettingsRow label={t('common.loading')} />
          </Match>
          <Match when={teamQuery.isError}>
            <SettingsRow label={t('settingsTasks.loadFailed')}>
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  fireAndForget(teamQuery.refetch(), 'tasks-settings')
                }
              >
                {t('common.retry')}
              </Button>
            </SettingsRow>
          </Match>
        </Switch>
      </SettingsCard>
    </SettingsSection>
  );
}
