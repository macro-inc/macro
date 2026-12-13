import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import { createAutomaticReloadHold } from '@core/util/reloadForNewerBuild';
import { Button, Skeleton } from '@ui';
import {
  type Component,
  createEffect,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { StatusSectionLabel } from '../../components/status-card';
import { StatusLeaveDialog } from '../../components/status-leave-dialog';
import { SettingsCard, SettingsRow } from '../../primitives';
import {
  createStatusCard,
  type StatusCardState,
} from '../../primitives/create-status-card';
import {
  createStatusPage,
  createStatusPageLeave,
} from '../../primitives/create-status-page';
import type {
  StatusCatalogAdapter,
  StatusTarget,
} from '../../primitives/status-catalog-adapter';

/** The desktop or phone statuses card. */
export type StatusCardView = Component<{ card: StatusCardState }>;

export type LeaveGuard = (signal?: AbortSignal) => boolean | Promise<boolean>;

/** A section: its label, then its statuses card once the catalog loads. */
function StatusSection(props: {
  card: StatusCardView;
  adapter: StatusCatalogAdapter;
  target: StatusTarget;
  page: ReturnType<typeof createStatusPage>;
  label?: string;
  teamId?: string;
}) {
  const catalog = props.adapter.catalog(props.target);
  const card = createStatusCard({
    target: props.target,
    catalog,
    teamId: props.teamId,
  });
  onCleanup(props.page.register(card));
  usePending(
    `settings.tasks.catalog.${props.target}`,
    () => catalog.loading() || card.saving()
  );

  return (
    <section class="flex flex-col gap-2">
      <Show when={props.label}>
        {(label) => (
          <StatusSectionLabel
            label={label()}
            locked={
              props.target === 'team' &&
              catalog.saved() !== undefined &&
              !card.canEdit()
            }
          />
        )}
      </Show>
      <Switch>
        <Match when={catalog.failed()}>
          <SettingsCard>
            <SettingsRow
              label={
                <span role="alert" class="text-failure">
                  {t('settingsTasks.statusesLoadFailed')}
                </span>
              }
            >
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  fireAndForget(catalog.retry(), 'task-status-retry')
                }
              >
                {t('common.retry')}
              </Button>
            </SettingsRow>
          </SettingsCard>
        </Match>
        <Match when={catalog.saved()}>
          <Dynamic component={props.card} card={card} />
        </Match>
        <Match when={true}>
          <Skeleton.Row label={t('settingsTasks.statuses')} variant="entity" />
        </Match>
      </Switch>
    </section>
  );
}

/**
 * The statuses part of Settings → Tasks: with a team, the team's card, then
 * Yours; without one, a single card. Each card keeps its own draft. Leaving
 * with unsaved changes asks first; the caller routes every way out of the
 * page through `registerLeave`.
 */
export function TaskStatusSettingsPage(props: {
  /** The desktop or phone statuses card. */
  card: StatusCardView;
  /** Where the catalogs are read and saved. */
  adapter: StatusCatalogAdapter;
  registerLeave: (guard: LeaveGuard) => () => void;
}) {
  const page = createStatusPage();
  const leave = createStatusPageLeave(page);
  onCleanup(props.registerLeave(leave.requestLeave));

  // The leave dialog saves every changed card, traced as one operation.
  const saveAndLeave = async () => {
    const targets = page.dirty().map((card) => card.target);
    const operation = startUiOperation('settings.task_statuses.leave_save', {
      attributes: {
        'status_catalog.targets': targets.join(','),
        'status_catalog.cards': targets.length,
      },
    });
    try {
      await operation.run(() => page.save());
    } finally {
      operation.finish(page.dirty().length === 0 ? 'success' : 'error');
      operation.afterPaint();
    }
  };

  const hasChanges = () => page.dirty().length > 0;
  createAutomaticReloadHold(hasChanges);
  const beforeUnload = (event: BeforeUnloadEvent) => {
    event.preventDefault();
    event.returnValue = '';
  };
  createEffect(() => {
    if (!hasChanges()) return;
    window.addEventListener('beforeunload', beforeUnload);
    onCleanup(() => window.removeEventListener('beforeunload', beforeUnload));
  });

  return (
    <>
      <Show
        when={props.adapter.team()}
        keyed
        fallback={
          <StatusSection
            card={props.card}
            adapter={props.adapter}
            target="personal"
            page={page}
          />
        }
      >
        {(team) => (
          <>
            <StatusSection
              card={props.card}
              adapter={props.adapter}
              target="team"
              page={page}
              label={team.name}
              teamId={team.id}
            />
            <StatusSection
              card={props.card}
              adapter={props.adapter}
              target="personal"
              page={page}
              label={t('settingsTasks.yours')}
            />
          </>
        )}
      </Show>
      <StatusLeaveDialog
        open={leave.open()}
        saving={leave.saving()}
        error={leave.error()}
        onKeepEditing={leave.keepEditing}
        onDiscard={leave.discard}
        onSave={() =>
          fireAndForget(leave.save(saveAndLeave), 'task-status-leave')
        }
      />
    </>
  );
}
