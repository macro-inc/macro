import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryReadyGate } from '@queries/gate';
import {
  usePatchTaskSettingsMutation,
  useTaskSettingsQuery,
} from '@queries/properties/task-settings';
import type { TaskCompletionSettings as CompletionPolicy } from '@service-properties/generated/schemas/taskCompletionSettings';
import { Button, Skeleton, ToggleSwitch } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from './primitives';

export function TasksSettings() {
  const query = useTaskSettingsQuery();
  const save = usePatchTaskSettingsMutation();
  usePending('settings.tasks.policy', () => query.isLoading);
  const settings = () => (queryReadyGate(query) ? query.data : undefined);
  const pending = () => save.isPending || query.isFetching;
  const setPolicy = async (policy: CompletionPolicy, enabled: boolean) => {
    if (!policy.can_edit || pending()) return;
    if (enabled === policy.prevent_completing_blocked_tasks) return;
    const operation = startUiOperation('tasks.settings.update', {
      attributes: {
        'settings.scope': policy.scope,
        'settings.enabled': enabled,
      },
    });
    try {
      await operation.run(() =>
        save.mutateAsync({
          scope: policy.scope,
          team_id: policy.team_id,
          prevent_completing_blocked_tasks: enabled,
        })
      );
    } catch (error) {
      operation.finish('error');
      throw error;
    } finally {
      operation.afterPaint();
    }
  };

  return (
    <SettingsPage title={t('settingsNav.tabTasks')}>
      <Switch>
        <Match when={settings()}>
          {(current) => (
            <>
              <SettingsSection
                title={t('settingsTasks.personal')}
                target="Prevent completing blocked tasks"
                description={t('settingsTasks.personalScope')}
              >
                <TaskCompletionSettings
                  enabled={current().personal.prevent_completing_blocked_tasks}
                  canEdit={current().personal.can_edit}
                  pending={pending()}
                  onChange={(enabled) =>
                    fireAndForget(
                      setPolicy(current().personal, enabled),
                      'tasks-settings'
                    )
                  }
                />
              </SettingsSection>
              <Show when={current().team}>
                {(team) => (
                  <SettingsSection
                    title={team().team_name ?? t('settingsTasks.team')}
                    target="Team task completion"
                    description={t('settingsTasks.teamScope')}
                  >
                    <TaskCompletionSettings
                      enabled={team().prevent_completing_blocked_tasks}
                      canEdit={team().can_edit}
                      pending={pending()}
                      onChange={(enabled) =>
                        fireAndForget(
                          setPolicy(team(), enabled),
                          'tasks-settings'
                        )
                      }
                    />
                  </SettingsSection>
                )}
              </Show>
            </>
          )}
        </Match>
        <Match when={query.isError}>
          <SettingsCard>
            <SettingsRow label={t('settingsTasks.loadFailed')}>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => fireAndForget(query.refetch(), 'tasks-settings')}
              >
                {t('common.retry')}
              </Button>
            </SettingsRow>
          </SettingsCard>
        </Match>
        <Match when={query.isPending}>
          <Skeleton.Row label={t('settingsNav.tabTasks')} variant="entity" />
        </Match>
      </Switch>
    </SettingsPage>
  );
}

/** Scope-independent completion row for personal and team settings groups. */
export function TaskCompletionSettings(props: {
  enabled: boolean;
  canEdit: boolean;
  pending: boolean;
  onChange: (enabled: boolean) => void;
}) {
  return (
    <SettingsCard>
      <SettingsRow
        label={t('settingsTasks.preventCompletingBlockedTasks')}
        description={props.canEdit ? undefined : t('settingsTasks.adminsOnly')}
      >
        <ToggleSwitch
          size="md"
          checked={props.enabled}
          disabled={!props.canEdit || props.pending}
          onChange={props.onChange}
          aria-label={t('settingsTasks.preventCompletingBlockedTasks')}
        />
      </SettingsRow>
    </SettingsCard>
  );
}
