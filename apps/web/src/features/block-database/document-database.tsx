import { usePending } from '@app/observability/flow';
import { EntityIcon } from '@core/component/EntityIcon';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { toast } from '@core/component/Toast/Toast';
import { useOptionalUserContext } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode } from '@core/util/result';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import {
  onDatabaseBatchCommitted,
  undoDatabaseChange,
  useDatabaseDetailQuery,
} from '@queries/storage/databases';
import { useDatabaseTableChangedSync } from '@queries/storage/databases-sync';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import { getEntityGraphqlClient } from '@service-storage/graphql-soup';
import { Button, Card, Tooltip } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { shareEntity } from '../access-requests/core/types';
import { DatabaseEditorToolbar } from '../database/components/database-editor-toolbar';
import { DatabaseTitle } from '../database/components/database-title';
import { ViewSelect } from '../database/components/view-select';
import type { DatabaseRelatedDestination } from '../database/core/database-relations';
import type { ViewChange } from '../database/core/view-state';
import { allRecordsView } from '../database/core/views';
import { databaseEntityMessage } from '../database/core/write-failure';
import { createDatabaseUndo } from '../database/primitives/undo-controller';
import type { DatabaseRecordsActions } from '../database/views/database-records-view';
import { DatabaseGridSkeleton } from './component/DatabaseCardSkeleton';
import {
  DatabaseEmbedAccess,
  DatabaseEmbedUnavailable,
} from './component/DatabaseEmbedAccess';
import { DatabaseGrid } from './component/DatabaseGrid';
import { renameDatabase } from './queries/rename-database';
import { toViewColumn } from './queries/table-rows';

/** The Macro database editor hosted in markdown, without a nested app block. */
export function DocumentDatabase(props: {
  databaseId: string;
  params?: Record<string, string>;
  collapsed?: boolean;
  onToggle: () => void;
  onLocationChange?: (params: Record<string, string>) => void;
}) {
  const databaseId = props.databaseId;
  const [recordActions, setRecordActions] =
    createSignal<DatabaseRecordsActions>();
  useDatabaseTableChangedSync(() => databaseId);
  const detail = useDatabaseDetailQuery(() => databaseId);
  usePending('database.embed.detail', () => detail.isLoading);
  const user = useOptionalUserContext();
  const requestTarget = () => {
    if (!user?.isAuthenticated() || !detail.isError) return;
    if (
      thrownResultErrorHasCode(detail.error, 'UNAUTHORIZED') ||
      thrownResultErrorHasCode(detail.error, 'FORBIDDEN')
    )
      return shareEntity('database', databaseId);
  };
  const retry = () => fireAndForget(detail.refetch(), 'database-view');
  let retriedAfterGrant = false;
  createEffect(() => {
    if (detail.isSuccess) retriedAfterGrant = false;
  });
  const retryAfterGrant = () => {
    if (retriedAfterGrant) return;
    retriedAfterGrant = true;
    retry();
  };
  const location = () => props.params ?? {};
  const [changedViews, setChangedViews] = createSignal<
    Record<string, DatabaseView>
  >({});
  const tables = () => (detail.isSuccess ? detail.data.tables : []);
  const table = createMemo(() => {
    const id = location().tableId;
    return id ? tables().find((entry) => entry.table.id === id) : tables()[0];
  });
  const canEdit = createMemo(
    () =>
      detail.isSuccess &&
      (detail.data.grant === 'edit' || detail.data.grant === 'owner')
  );
  const name = () =>
    detail.isSuccess ? detail.data.database.name : 'Database';
  const baseView = () => {
    const current = table();
    if (!current) return;
    return (
      current.views.find((view) => view.id === location().viewId) ??
      allRecordsView(current.table)
    );
  };
  const view = () => {
    const base = baseView();
    return base && (changedViews()[base.id] ?? base);
  };
  // Filters, sorting and column widths belong to this visit, not the shared view.
  const changeView = (change: ViewChange) => {
    const current = view();
    if (current)
      setChangedViews((views) => ({
        ...views,
        [current.id]: { ...current, ...change },
      }));
  };
  const selectLocation = (next: Record<string, string>) => {
    props.onLocationChange?.(next);
  };
  const open = (
    target: { databaseId: string } & Record<string, string> = {
      databaseId,
      ...location(),
      tableId: table()?.table.id ?? '',
      viewId: view()?.id ?? '',
    }
  ) => openDocument('database', target.databaseId, target, true);
  const openRelated = (target: DatabaseRelatedDestination) => open(target);
  const undo = createDatabaseUndo({
    undoChange: (change) => undoDatabaseChange(databaseId, change),
    onCommitted: (listener) =>
      onCleanup(
        onDatabaseBatchCommitted((batch) => {
          if (batch.databaseId === databaseId)
            listener({
              ops: batch.ops,
              changes: batch.changes.map(({ change }) => change),
            });
        })
      ),
    offer: (label, revert) =>
      toast.success(label, {
        dismissStyle: 'icon',
        actionLayout: 'inline',
        actions: [
          { label: 'Undo', icon: ArrowCounterClockwise, onClick: revert },
        ],
      }),
  });

  return (
    <Card
      variant="raised"
      role="region"
      aria-label={detail.isSuccess ? `Database: ${name()}` : 'Database'}
      contentEditable={false}
      data-lexical-interactive
      class="@container/database my-2 overflow-hidden"
      onKeyDown={(event) => {
        // The card's event boundary keeps these out of outer Lexical.
        event.stopPropagation();
        const target = event.target;
        const editable =
          target instanceof Element &&
          target.closest('[contenteditable="true"]');
        const typing =
          target instanceof Element &&
          (target.closest('input, textarea') ||
            (editable && event.currentTarget.contains(editable)));
        if (
          typing ||
          !(event.metaKey || event.ctrlKey) ||
          event.key.toLowerCase() !== 'z'
        )
          return;
        event.preventDefault();
        if (event.shiftKey) fireAndForget(undo.redo(), 'database-view');
        else fireAndForget(undo.undo(), 'database-view');
      }}
    >
      <div class="flex min-w-0 flex-wrap items-center gap-2 px-3 py-2">
        <EntityIcon
          targetType="database"
          appearance={
            detail.isSuccess ? detail.data.database.appearance : undefined
          }
          size="sm"
          class="shrink-0 text-ink-muted"
        />
        <div class="min-w-0 flex-1">
          <DatabaseTitle
            name={name()}
            canEdit={canEdit() && !props.collapsed}
            onRename={(next) => {
              renameDatabase(getEntityGraphqlClient(), databaseId, next).mapErr(
                (failure) =>
                  toast.failure(databaseEntityMessage(failure, 'rename'))
              );
            }}
          />
        </div>
        <Show when={detail.isSuccess && !canEdit()}>
          <span class="text-xs text-ink-muted">Read only</span>
        </Show>
        <Show when={detail.isSuccess}>
          <Button variant="ghost" size="sm" onClick={() => open()}>
            <ArrowSquareOut class="size-3.5" /> Open
          </Button>
        </Show>
        <Button variant="ghost" size="sm" onClick={props.onToggle}>
          {props.collapsed ? 'Expand' : 'Collapse'}
        </Button>
      </div>
      <Show when={!props.collapsed}>
        <Show
          when={detail.isSuccess}
          fallback={
            <Switch fallback={<DatabaseGridSkeleton />}>
              <Match when={requestTarget()}>
                {(entity) => (
                  <DatabaseEmbedAccess
                    entity={entity()}
                    onGranted={retryAfterGrant}
                    onRetry={retry}
                  />
                )}
              </Match>
              <Match when={detail.isError}>
                <DatabaseEmbedUnavailable onRetry={retry} />
              </Match>
            </Switch>
          }
        >
          <Show
            when={table()}
            fallback={
              <p role="alert" class="px-3 py-5 text-sm text-ink-muted">
                This table no longer exists. Open the database to choose another
                table.
              </p>
            }
          >
            {(shown) => (
              <Show when={view()}>
                {(currentView) => (
                  <div class="flex h-96 min-h-0 flex-col border-t border-edge-divider">
                    <div class="shrink-0 border-b border-edge-divider">
                      <DatabaseEditorToolbar
                        columns={shown().columns.map(toViewColumn)}
                        view={currentView()}
                        onChangeView={changeView}
                        onCreateRecord={
                          canEdit()
                            ? () =>
                                fireAndForget(
                                  recordActions()?.createRecord(),
                                  'database-view'
                                )
                            : undefined
                        }
                        canCreateRecord={!!recordActions()}
                        creating={recordActions()?.pending()}
                        createRecordLabel="New row"
                        selection={
                          <>
                            <Tooltip
                              label={shown().table.name}
                              class="min-w-0 max-w-40"
                            >
                              <ViewSelect
                                label="Database table"
                                class="min-w-0 max-w-40"
                                value={shown().table.id}
                                options={tables().map(({ table }) => ({
                                  value: table.id,
                                  label: table.name,
                                }))}
                                onChange={(tableId) =>
                                  selectLocation({
                                    ...location(),
                                    tableId,
                                    viewId: '',
                                  })
                                }
                              />
                            </Tooltip>
                            <Show when={shown().views.length}>
                              <Tooltip
                                label={currentView().name}
                                class="min-w-0 max-w-40"
                              >
                                <ViewSelect
                                  label="Database view"
                                  class="min-w-0 max-w-40"
                                  value={currentView().id}
                                  options={[
                                    allRecordsView(shown().table),
                                    ...shown().views,
                                  ].map((view) => ({
                                    value: view.id,
                                    label: view.name,
                                  }))}
                                  onChange={(viewId) =>
                                    selectLocation({
                                      ...location(),
                                      tableId: shown().table.id,
                                      viewId,
                                    })
                                  }
                                />
                              </Tooltip>
                            </Show>
                          </>
                        }
                      />
                    </div>
                    <DatabaseGrid
                      host="document"
                      schema="cached"
                      contentClass="m-3 rounded-lg border border-edge-divider bg-panel"
                      databaseId={databaseId}
                      table={shown()}
                      canEdit={canEdit()}
                      view={currentView()}
                      stored={false}
                      onViewChange={changeView}
                      onClearConstraints={() =>
                        changeView({
                          query: { ...currentView().query, filter: null },
                        })
                      }
                      onOpenRelated={openRelated}
                      // The card is too small for the record panel: a clicked row opens in the full table.
                      // Hosts without splits, such as call chat, keep the panel.
                      onOpenRecord={(rowId) => {
                        const opened = open({
                          databaseId,
                          tableId: shown().table.id,
                          viewId: currentView().id,
                          rowId,
                        });
                        return !!opened && opened.status !== 'unavailable';
                      }}
                      actionsRef={setRecordActions}
                    />
                  </div>
                )}
              </Show>
            )}
          </Show>
        </Show>
      </Show>
    </Card>
  );
}
