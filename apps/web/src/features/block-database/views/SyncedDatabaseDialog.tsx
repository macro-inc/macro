import { t } from '@app/lib/i18n';
import { LoadingSpinner } from '@core/component/LoadingSpinner';
import { useSettingsState } from '@core/constant/SettingsState';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import type { DatabaseSyncSource } from '@service-cognition/generated/schemas/databaseSyncSource';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';
import type { ManagedDialogProps } from '@ui/components/ImperativeDialog';
import { Panel } from '@ui/components/Panel';
import { createSignal, Match, onCleanup, Show, Switch } from 'solid-js';
import { SyncSourceOptions } from '../component/SyncSourceOptions';
import { syncSourceKey, syncSourceName } from '../core/database-syncs';
import {
  beginSyncedDatabaseAttempt,
  createSyncedDatabase,
  discardSyncedDatabaseAttempt,
  keepSyncedDatabaseAttempt,
  renewSyncedDatabaseAttemptSync,
  type SyncedDatabaseAttempt,
  type SyncedDatabaseFailure,
  useDatabaseSyncSources,
} from '../queries/database-syncs';

/** What to tell the user about a create that did not finish. */
function createFailureMessage(failure: SyncedDatabaseFailure): string {
  if (failure.rateLimited) {
    return failure.retryAfterSeconds === undefined
      ? t('databaseSyncs.sourceBusy')
      : t('databaseSyncs.sourceBusyFor', { count: failure.retryAfterSeconds });
  }
  if (failure.stale) return t('databaseSyncs.staleAttempt');
  if (failure.conflict) return t('databaseSyncs.syncConflict');
  return failure.step === 'sync'
    ? t('databaseSyncs.syncAddFailed')
    : t('databaseSyncs.createDatabaseFailed');
}

/** Pick a source and create a database whose table mirrors it. */
export function SyncedDatabaseDialog(
  props: ManagedDialogProps & {
    /** UI surface the creation came from, for analytics. */
    createdFrom: string;
    onCreated: (databaseId: string) => void;
  }
) {
  const sources = useDatabaseSyncSources();
  const { openSettings } = useSettingsState();
  const [pendingKey, setPendingKey] = createSignal<string>();
  const userId = useUserId();
  const [failed, setFailed] = createSignal<
    SyncedDatabaseFailure & {
      sourceKey: string;
      attempt: SyncedDatabaseAttempt;
    }
  >();
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const loadedSources = () => (sources.isPending ? undefined : sources.data);

  function openConnections() {
    // Leaving mid-create would orphan the request's outcome.
    if (pendingKey()) return;
    props.onOpenChange(false);
    openSettings('Connected');
  }

  async function create(source: DatabaseSyncSource) {
    if (pendingKey()) return;
    const key = syncSourceKey(source);
    const user = userId() ?? '';
    const attempt = beginSyncedDatabaseAttempt(user, key);
    setPendingKey(key);
    setFailed(undefined);
    const result = await Telemetry.span(
      'database.sync.create_database',
      async (span) => {
        span.setAttr('database.id', attempt.databaseId);
        span.setAttr('database_sync.id', attempt.syncId);
        span.setAttr('database_sync.source', source.kind);
        const name = syncSourceName(source, loadedSources());
        let created = await createSyncedDatabase(
          attempt,
          source,
          name,
          props.createdFrom,
          span
        );
        // A taken sync id (the sync was stopped meanwhile) never succeeds:
        // retry once under a new one, in the same database.
        if (
          created.isErr() &&
          created.error.idTaken &&
          renewSyncedDatabaseAttemptSync(user, key, attempt)
        ) {
          span.setAttr('database_sync.id', attempt.syncId);
          span.setAttr('database_sync.id_renewed', true);
          created = await createSyncedDatabase(
            attempt,
            source,
            name,
            props.createdFrom,
            span
          );
        }
        if (created.isErr()) span.error('Could not create a synced database');
        return created;
      }
    );
    if (result.isOk() || result.error.stale) {
      // A finished attempt is done; a stale one can't finish, so the next
      // choice starts a new database.
      discardSyncedDatabaseAttempt(user, key, attempt);
    } else {
      keepSyncedDatabaseAttempt(user, key, attempt);
    }
    if (disposed) return;
    setPendingKey(undefined);
    if (result.isErr()) {
      setFailed({ ...result.error, sourceKey: key, attempt });
      return;
    }
    props.onOpenChange(false);
    props.onCreated(result.value.databaseId);
  }

  return (
    <Dialog
      open={props.open}
      class="w-120 max-w-[calc(100vw-2rem)]"
      onOpenChange={(open) =>
        !open && !pendingKey() && props.onOpenChange(false)
      }
    >
      <Panel>
        <Panel.Body>
          <div class="flex min-w-0 flex-col gap-4 p-5">
            <div>
              <Dialog.Title class="text-base font-semibold">
                {t('databaseSyncs.pickerTitle')}
              </Dialog.Title>
              <Dialog.Description class="mt-1 text-sm text-ink-muted">
                {t('databaseSyncs.pickerDescription')}
              </Dialog.Description>
            </div>
            <Switch>
              <Match when={sources.isPending}>
                <div class="flex justify-center py-3">
                  <LoadingSpinner />
                </div>
              </Match>
              <Match when={sources.isError && !loadedSources()}>
                <p class="text-sm text-failure" role="alert">
                  {t('databaseSyncs.sourcesFailed')}
                </p>
              </Match>
              <Match when={loadedSources()}>
                {(loaded) => (
                  <SyncSourceOptions
                    sources={loaded()}
                    syncedKeys={[]}
                    pendingKey={pendingKey()}
                    onChoose={(source) =>
                      fireAndForget(create(source), 'synced-database')
                    }
                    onOpenConnections={openConnections}
                  />
                )}
              </Match>
            </Switch>
            <Show when={failed()}>
              {(failure) => (
                <div class="flex flex-col items-start gap-2">
                  <p class="text-sm text-failure" role="alert">
                    {createFailureMessage(failure())}
                  </p>
                  <Show when={failure().step === 'sync' && !failure().stale}>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      disabled={pendingKey() !== undefined}
                      onClick={() => {
                        discardSyncedDatabaseAttempt(
                          userId() ?? '',
                          failure().sourceKey,
                          failure().attempt
                        );
                        setFailed(undefined);
                      }}
                    >
                      {t('databaseSyncs.startOver')}
                    </Button>
                  </Show>
                </div>
              )}
            </Show>
            <div class="flex justify-end">
              <Button
                type="button"
                variant="ghost"
                disabled={pendingKey() !== undefined}
                onClick={() => props.onOpenChange(false)}
              >
                {t('databaseSyncs.cancel')}
              </Button>
            </div>
          </div>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
