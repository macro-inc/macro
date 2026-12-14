import { usePending } from '@app/observability/flow';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { EntityIcon } from '@core/component/EntityIcon';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { LexicalWrapperContext } from '@core/component/LexicalMarkdown/context/LexicalWrapperContext';
import { toast } from '@core/component/Toast/Toast';
import { useOptionalUserContext } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { createLatestValueSender } from '@core/util/latestValueSender';
import { thrownResultErrorHasCode } from '@core/util/result';
import { isFocusUnclaimed } from '@core/util/unclaimedFocus';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import ArrowsIn from '@icon/system/regular/arrows-in.svg';
import ArrowsOut from '@icon/system/regular/arrows-out-simple.svg';
import {
  onDatabaseBatchCommitted,
  undoDatabaseChange,
  useDatabaseDetailQuery,
} from '@queries/storage/databases';
import { useDatabaseTableChangedSync } from '@queries/storage/databases-sync';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import { getEntityGraphqlClient } from '@service-storage/graphql-soup';
import { Button } from '@ui';
import { ButtonGroup } from '@ui/components/ButtonGroup';
import { $getSelection } from 'lexical';
import {
  createEffect,
  createMemo,
  createSignal,
  getOwner,
  Match,
  onCleanup,
  runWithOwner,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import { match } from 'ts-pattern';
import { shareEntity } from '../access-requests/core/types';
import {
  CreateRecordButton,
  ViewOptions,
} from '../database/components/database-editor-toolbar';
import { DatabaseTitle } from '../database/components/database-title';
import { ViewSelect } from '../database/components/view-select';
import type { DatabaseRelatedDestination } from '../database/core/database-relations';
import type { ViewChange } from '../database/core/view-state';
import { allRecordsView } from '../database/core/views';
import { databaseEntityMessage } from '../database/core/write-failure';
import { createDatabaseUndo } from '../database/primitives/undo-controller';
import type { DatabaseRecordsActions } from '../database/views/database-records-view';
import { useDatabaseEditor } from '../database-v2/primitives/database-editor';
import { DatabaseGridSkeleton } from './component/DatabaseCardSkeleton';
import {
  DatabaseDraftTitle,
  type DraftTitleExit,
} from './component/DatabaseDraftTitle';
import {
  DatabaseEmbedAccess,
  DatabaseEmbedUnavailable,
} from './component/DatabaseEmbedAccess';
import { DatabaseGrid } from './component/DatabaseGrid';
import { renameDatabase } from './queries/rename-database';
import { toViewColumn } from './queries/table-rows';

const MAX_INLINE_RECORDS = 12;

/** The Macro database editor hosted in markdown, without a nested app block. */
export function DocumentDatabase(props: {
  databaseId: string;
  params?: Record<string, string>;
  collapsed?: boolean;
  onToggle: () => void;
  onLocationChange?: (params: Record<string, string>) => void;
  /** Where focus goes once a database just created here mounts. */
  mountFocus?: 'title' | 'firstCell';
  /** Esc in the new database's title: hand the caret back to the document. */
  onLeave?: () => void;
}) {
  const databaseId = props.databaseId;
  const [recordActions, setRecordActions] =
    createSignal<DatabaseRecordsActions>();
  useDatabaseTableChangedSync(() => databaseId);
  const detail = useDatabaseDetailQuery(() => databaseId);
  usePending('database.embed.detail', () => detail.isLoading);
  const databaseEditor = useDatabaseEditor();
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
  const [drafting, setDrafting] = createSignal(props.mountFocus === 'title');
  /** A pending first-cell handoff, and where focus was when it was asked for. */
  const [firstCellRequest, setFirstCellRequest] = createSignal<{
    from: Element | null;
  }>();
  let card: HTMLDivElement | undefined;
  const editor = useContext(LexicalWrapperContext)?.editor;
  // Inserting the card clears the editor's selection, but its root keeps DOM
  // focus: that still counts as free.
  const isEditorRootFree = () =>
    !!editor &&
    editor.getRootElement() === document.activeElement &&
    editor.getEditorState().read(() => $getSelection() === null);
  // Only take focus nobody else has.
  const canTakeFocus = () => isFocusUnclaimed(card) || isEditorRootFree();
  // This mounts after the card does: by then the person may be elsewhere.
  if (props.mountFocus === 'firstCell' && canTakeFocus())
    setFirstCellRequest({ from: document.activeElement });
  /** Focus is still where the handoff was asked from, or nowhere. */
  const isFreeSince = (from: Element | null) => () => {
    const active = document.activeElement;
    // The editor root counts only while it holds no caret.
    const sameOrigin = active === from && active !== editor?.getRootElement();
    return (
      sameOrigin ||
      !active ||
      active === document.body ||
      active === card ||
      isEditorRootFree()
    );
  };
  const owner = getOwner();
  // The grid hands over its actions once it mounts, and its rows load after
  // that: the person may have moved, even within the card, at either point.
  createEffect(() => {
    const actions = recordActions();
    const request = firstCellRequest();
    if (!request || !actions) return;
    setFirstCellRequest(undefined);
    const isFree = isFreeSince(request.from);
    if (!isFree()) return;
    // The wait for rows must outlive this effect, which reruns right away.
    fireAndForget(
      runWithOwner(owner, () => actions.focusFirstCell(isFree)) ??
        Promise.resolve(),
      'database-view'
    );
  });
  // Both title controls save through one queue, so a slow draft save can
  // never land after a rename made in the title that replaced it.
  const names = createLatestValueSender<string>({
    surface: 'database-view',
    send: (next) =>
      renameDatabase(getEntityGraphqlClient(), databaseId, next).match(
        () => true,
        (failure) => {
          toast.failure(databaseEntityMessage(failure, 'rename'));
          return false;
        }
      ),
  });
  const rename = (next: string) =>
    fireAndForget(names.send(next), 'database-view');
  const exitDraft = (exit: DraftTitleExit) => {
    setDrafting(false);
    match(exit)
      .with('firstCell', () =>
        setFirstCellRequest({ from: document.activeElement })
      )
      .with('leave', () => props.onLeave?.())
      .with('blur', () => undefined)
      .exhaustive();
  };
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
    <div
      ref={card}
      role="region"
      aria-label={detail.isSuccess ? `Database: ${name()}` : 'Database'}
      contentEditable={false}
      data-lexical-interactive
      class="group/database @container/database my-2"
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
      <div class="flex min-h-10 min-w-0 items-center gap-2 py-1">
        <EntityIcon
          targetType="database"
          appearance={
            detail.isSuccess ? detail.data.database.appearance : undefined
          }
          size="sm"
          class="shrink-0 text-ink-muted"
        />
        <div class="flex min-w-0 max-w-full items-center">
          <Show
            when={
              drafting() && !props.collapsed && (!detail.isSuccess || canEdit())
            }
            fallback={
              <DatabaseTitle
                compact
                name={name()}
                canEdit={canEdit() && !props.collapsed}
                onRename={rename}
              />
            }
          >
            <DatabaseDraftTitle
              onRename={names.send}
              onExit={exitDraft}
              canTakeFocus={canTakeFocus}
            />
          </Show>
        </div>
        <div
          class="flex min-w-0 flex-1 items-center justify-end gap-1"
          classList={{
            'pointer-events-none opacity-0 transition-opacity duration-120 motion-reduce:transition-none group-hover/database:pointer-events-auto group-hover/database:opacity-100 group-focus-within/database:pointer-events-auto group-focus-within/database:opacity-100 has-[[aria-haspopup][aria-expanded=true]]:pointer-events-auto has-[[aria-haspopup][aria-expanded=true]]:opacity-100':
              !isTouchDevice(),
          }}
        >
          <Show when={!props.collapsed && table()}>
            {(shown) => (
              <Show when={view()}>
                {(currentView) => (
                  <>
                    <div class="mr-auto flex min-w-0 items-center gap-1">
                      <ViewSelect
                        label="Database table"
                        class="min-w-0 max-w-40"
                        truncatedTooltip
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
                      <Show when={shown().views.length}>
                        <ViewSelect
                          label="Database view"
                          class="min-w-0 max-w-40"
                          truncatedTooltip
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
                      </Show>
                    </div>
                    <ViewOptions
                      columns={shown().columns.map(toViewColumn)}
                      view={currentView()}
                      onChangeView={changeView}
                    />
                  </>
                )}
              </Show>
            )}
          </Show>
          {/* Navigation is its own island, sized like the view options beside it. */}
          <HeaderActionGroup label="Database embed">
            <Show when={detail.isSuccess}>
              <ButtonGroup.Button
                aria-label="Open database"
                tooltip="Open database"
                variant="ghost"
                size="icon-md"
                onClick={() => open()}
              >
                <ArrowSquareOut class="size-4 touch:size-3.5" />
              </ButtonGroup.Button>
            </Show>
            <ButtonGroup.Button
              aria-label={props.collapsed ? 'Expand' : 'Collapse'}
              aria-expanded={!props.collapsed}
              tooltip={props.collapsed ? 'Expand' : 'Collapse'}
              variant="ghost"
              size="icon-md"
              onClick={props.onToggle}
            >
              <Show
                when={!props.collapsed}
                fallback={<ArrowsOut class="size-4 touch:size-3.5" />}
              >
                <ArrowsIn class="size-4 touch:size-3.5" />
              </Show>
            </ButtonGroup.Button>
          </HeaderActionGroup>
        </div>
        <Show when={detail.isSuccess && !canEdit()}>
          <span class="shrink-0 text-xs text-ink-muted">Read only</span>
        </Show>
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
                  <div
                    class="flex min-h-0 flex-col"
                    classList={{
                      'h-96': currentView().layout.kind !== 'table',
                    }}
                  >
                    {/* The v2 editor brings its own header actions. */}
                    <Show
                      when={
                        databaseEditor() === 'old' &&
                        canEdit() &&
                        currentView().layout.kind !== 'table'
                      }
                    >
                      <div class="flex justify-end">
                        <CreateRecordButton
                          label="New row"
                          onCreateRecord={() =>
                            fireAndForget(
                              recordActions()?.createRecord(),
                              'database-view'
                            )
                          }
                          canCreateRecord={!!recordActions()}
                          creating={recordActions()?.pending()}
                        />
                      </div>
                    </Show>
                    <DatabaseGrid
                      host="document"
                      schema="cached"
                      contentClass={
                        currentView().layout.kind === 'table'
                          ? ''
                          : 'm-3 rounded-lg border border-edge-divider bg-panel'
                      }
                      tablePreview={
                        currentView().layout.kind === 'table'
                          ? {
                              maxRecords: MAX_INLINE_RECORDS,
                              renderFooter: (count, hasMorePages) => (
                                <div class="flex min-h-7 items-center px-1 text-xs text-ink-muted">
                                  <Show
                                    when={
                                      hasMorePages || count > MAX_INLINE_RECORDS
                                    }
                                    fallback={
                                      count === 1
                                        ? '1 record'
                                        : `${count} records`
                                    }
                                  >
                                    <Button
                                      variant="link"
                                      size="xs"
                                      onClick={() => open()}
                                    >
                                      {hasMorePages
                                        ? 'Open to see all records'
                                        : `Open to see all ${count} records`}
                                    </Button>
                                  </Show>
                                </div>
                              ),
                            }
                          : undefined
                      }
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
    </div>
  );
}
