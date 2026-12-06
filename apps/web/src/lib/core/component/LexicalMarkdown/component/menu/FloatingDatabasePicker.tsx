import { trashDatabase } from '@app/features/block-database/queries/trash-database';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { toast } from '@core/component/Toast/Toast';
import { useOptionalQuickAccess } from '@core/context/quickAccess/context';
import clickOutside from '@core/directive/clickOutside';
import { useCanEdit } from '@core/signal/permissions';
import { fireAndForget } from '@core/util/fireAndForget';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Telemetry } from '@macro-inc/observability';
import {
  createDatabase,
  useDatabaseDiscoverySync,
  useDatabasesQuery,
} from '@queries/storage/databases';
import { restoreEntity } from '@queries/storage/entity-mutations';
import { getEntityGraphqlClient } from '@service-storage/graphql-soup';
import { Input, Layer, Skeleton } from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
  useContext,
} from 'solid-js';
import { match } from 'ts-pattern';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import { floatWithElement } from '../../directive/floatWithElement';
import {
  type DatabasePickerRow,
  databasePickerPlugin,
  type PickableDatabase,
  databasePickerRows,
  registerCreatedDatabaseUndo,
} from '../../plugins/actions/database-picker';
import {
  embedDatabase,
  UNTITLED_DATABASE_NAME,
} from '../../plugins/actions/insert-database';
import {
  $restorePendingEmbedSelection,
  type PendingEmbedAnchor,
} from '../../plugins/actions/pending-embed';
import type { ActionContext } from '../../plugins/actions/types';
import { PendingEmbedPlaceholder } from '../misc/PendingEmbedPlaceholder';

false && floatWithElement;
false && clickOutside;

/** Existing databases shown before Show more, and how many each click adds. */
const FIRST_PAGE = 5;
const PAGE = 20;

type Pending = {
  anchor: PendingEmbedAnchor;
  context?: ActionContext;
} & (
  | { phase: 'picking' }
  /** A row was confirmed; the placeholder stays until the embed is in. */
  | { phase: 'saving'; label: string }
);

/**
 * The picker the Database command opens over a pending embed: search,
 * New empty database, then existing databases. Nothing is written to the
 * document or the drive until a row is confirmed.
 */
export function FloatingDatabasePicker(props: { canEdit?: Accessor<boolean> }) {
  const canEdit = props.canEdit ?? useCanEdit();
  const lexicalWrapper = useContext(LexicalWrapperContext);
  const editor = () => lexicalWrapper?.editor;
  const [pending, setPending] = createSignal<Pending>();
  const [placeholder, setPlaceholder] = createSignal<HTMLElement>();
  let search: HTMLInputElement | undefined;
  let created: ReturnType<typeof registerCreatedDatabaseUndo> | undefined;

  const open = (anchor: PendingEmbedAnchor, context?: ActionContext) => {
    // The Enter that confirmed the slash command is still being dispatched.
    setTimeout(() => setPending({ phase: 'picking', anchor, context }), 0);
  };

  createEffect(() => {
    const plugins = lexicalWrapper?.plugins;
    if (!plugins) return;
    plugins.useReactive(canEdit, () => {
      if (!canEdit()) return;
      return databasePickerPlugin({ onOpen: open });
    });
  });

  // A read-only switch ends the pick without writing.
  createEffect(() => {
    if (!canEdit()) setPending(undefined);
  });

  onMount(() => {
    const current = editor();
    if (!current) return;
    created = registerCreatedDatabaseUndo(current, {
      trash: (id) => trashCreated(id),
      restore: (id) =>
        fireAndForget(
          restoreEntity({ type: 'DATABASE', id }),
          'database-picker'
        ),
    });
    onCleanup(() => created?.dispose());
  });

  /** Ends the pick; `returnCaret` puts the caret back where it was typed. */
  const cancel = (returnCaret: boolean) => {
    const current = pending();
    const lexical = editor();
    setPending(undefined);
    if (!returnCaret || !current || !lexical) return;
    lexical.focus();
    lexical.update(() => {
      $restorePendingEmbedSelection(current.anchor);
    });
  };

  const confirm = (row: DatabasePickerRow, current: Pending) =>
    match(row)
      .with({ kind: 'more' }, () => undefined)
      .with({ kind: 'existing' }, (existing) =>
        fireAndForget(embedExisting(current, existing), 'database-picker')
      )
      .with({ kind: 'new' }, (fresh) =>
        fireAndForget(createAndEmbed(current, fresh.name), 'database-picker')
      )
      .exhaustive();

  const embedExisting = (
    current: Pending,
    row: { id: string; name: string }
  ) => {
    const lexical = editor();
    if (!lexical) return Promise.resolve();
    setPending({ ...current, phase: 'saving', label: row.name });
    return Telemetry.span('markdown.database_picker.embed', async (span) => {
      span.setAttr('database.id', row.id);
      span.setAttr('database.created', false);
      const cardKey = await embedDatabase(lexical, {
        anchor: current.anchor,
        databaseId: row.id,
        name: row.name,
        context: current.context,
      });
      span.setAttr('embed.inserted', cardKey !== undefined);
      setPending(undefined);
      if (cardKey) lexical.focus();
    });
  };

  const createAndEmbed = (current: Pending, typedName?: string) => {
    const lexical = editor();
    if (!lexical) return Promise.resolve();
    const name = typedName ?? UNTITLED_DATABASE_NAME;
    setPending({
      ...current,
      phase: 'saving',
      label: t('markdownEditor.creatingDatabase'),
    });
    return Telemetry.span('markdown.database_picker.embed', async (span) => {
      span.setAttr('database.created', true);
      const result = await span.span(
        'markdown.database_picker.create',
        async () => await createDatabase({ name, source: 'slash-menu' })
      );
      if (result.isErr()) {
        span.setAttr('error', 'create_failed');
        toast.failure(t('markdownEditor.databasePickerCreateFailed'));
        cancel(true);
        return;
      }
      const databaseId = result.value;
      span.setAttr('database.id', databaseId);
      const cardKey = await embedDatabase(lexical, {
        anchor: current.anchor,
        databaseId,
        name,
        context: current.context,
        mountFocus: typedName ? 'firstCell' : 'title',
      });
      setPending(undefined);
      if (!cardKey) {
        // The pending block went away while creating: leave no orphan behind.
        span.setAttr('embed.inserted', false);
        trashCreated(databaseId);
        return;
      }
      span.setAttr('embed.inserted', true);
      created?.add(databaseId);
    });
  };

  const trashCreated = (databaseId: string) =>
    fireAndForget(
      trashDatabase(getEntityGraphqlClient(), databaseId).mapErr((failure) =>
        Telemetry.error('markdown.database_picker.trash_failed', {
          failure: failure.kind,
        })
      ),
      'database-picker'
    );

  return (
    <Show when={editor()}>
      {(lexical) => (
        <Show when={pending()}>
          {(current) => (
            <>
              <PendingEmbedPlaceholder
                editor={lexical()}
                anchor={current().anchor}
                title={match(current())
                  .with({ phase: 'saving' }, (saving) => saving.label)
                  .with({ phase: 'picking' }, () =>
                    t('markdownEditor.pendingDatabaseTitle')
                  )
                  .exhaustive()}
                hint={t('markdownEditor.pendingDatabaseHint')}
                active={current().phase === 'picking'}
                ref={setPlaceholder}
                onActivate={() => search?.focus()}
                onGone={() => {
                  if (pending()?.phase === 'picking') cancel(false);
                }}
              />
              <Show when={current().phase === 'picking' && placeholder()}>
                {(anchor) => (
                  <DatabasePickerPanel
                    anchor={anchor()}
                    searchRef={(element) => {
                      search = element;
                    }}
                    onConfirm={(row) => confirm(row, current())}
                    onCancel={(returnCaret) => cancel(returnCaret)}
                  />
                )}
              </Show>
            </>
          )}
        </Show>
      )}
    </Show>
  );
}

function DatabasePickerPanel(props: {
  anchor: HTMLElement;
  searchRef: (element: HTMLInputElement) => void;
  onConfirm: (row: DatabasePickerRow) => void;
  onCancel: (returnCaret: boolean) => void;
}) {
  const databases = useDatabasesQuery();
  useDatabaseDiscoverySync(() => true);
  const quickAccess = useOptionalQuickAccess();
  const [query, setQuery] = createSignal('');
  const [visible, setVisible] = createSignal(FIRST_PAGE);
  const [highlight, setHighlight] = createSignal(0);
  const listId = `database-picker-${crypto.randomUUID()}`;

  const pickable = createMemo((): PickableDatabase[] => {
    if (!databases.isSuccess) return [];
    return databases.data
      .filter((listed) => !listed.database.trashed_at)
      .map((listed) => ({
        id: listed.database.id,
        name: listed.database.name,
        createdAt: listed.database.created_at,
        projectId: listed.database.project_id,
      }));
  });

  const locationOf = (database: PickableDatabase) => {
    if (!database.projectId) return;
    const item = quickAccess?.getById(database.projectId);
    return item?.kind === 'entity' ? item.data.name : undefined;
  };

  const rows = createMemo(() =>
    databasePickerRows(pickable(), query(), visible(), locationOf)
  );

  const updateQuery = (next: string) => {
    setQuery(next);
    setVisible(FIRST_PAGE);
    // A typed name that matches puts the first match under Enter.
    setHighlight(next.trim() && rows()[1]?.kind === 'existing' ? 1 : 0);
  };

  const move = (step: number) => {
    const count = rows().length;
    setHighlight((index) => (index + step + count) % count);
  };

  const activate = (row: DatabasePickerRow, index: number) => {
    if (row.kind === 'more') {
      setVisible((count) => count + PAGE);
      setHighlight(index);
      return;
    }
    props.onConfirm(row);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.isComposing) return;
    const handled = match(event.key)
      .with('ArrowDown', () => move(1))
      .with('ArrowUp', () => move(-1))
      .with('Tab', () => move(event.shiftKey ? -1 : 1))
      .with('Enter', () => {
        const row = rows()[highlight()];
        if (row) activate(row, highlight());
      })
      .with('Escape', () => props.onCancel(true))
      .otherwise(() => false);
    if (handled === false) return;
    event.preventDefault();
    event.stopPropagation();
  };

  onMount(() => {
    const input = document.getElementById(`${listId}-search`);
    if (input instanceof HTMLInputElement) input.focus();
  });

  const optionId = (index: number) => `${listId}-option-${index}`;

  return (
    <ScopedPortal scope="local">
      <Layer depth={2}>
        <div
          class="menu-surface z-action-menu flex max-h-[360px] w-[340px] max-w-[calc(100vw-1rem)] flex-col overflow-hidden p-1.5 cursor-default select-none"
          use:floatWithElement={{
            element: () => props.anchor,
            spacing: 8,
            floatingOptions: { placement: 'bottom-start' },
          }}
          use:clickOutside={(event) => {
            if (
              event.target instanceof Node &&
              props.anchor.contains(event.target)
            )
              return;
            props.onCancel(false);
          }}
        >
          <Input
            ref={props.searchRef}
            id={`${listId}-search`}
            size="md"
            role="combobox"
            aria-expanded="true"
            aria-controls={listId}
            aria-activedescendant={optionId(highlight())}
            aria-label={t('markdownEditor.databasePickerLabel')}
            placeholder={t('markdownEditor.databasePickerSearch')}
            autocomplete="off"
            spellcheck={false}
            value={query()}
            onInput={(event) => updateQuery(event.currentTarget.value)}
            onKeyDown={onKeyDown}
          />
          <div
            id={listId}
            role="listbox"
            aria-label={t('markdownEditor.databasePickerLabel')}
            class="mt-1.5 flex min-h-0 flex-col overflow-y-auto"
          >
            <For each={rows()}>
              {(row, index) => (
                <>
                  <Show when={index() === 1 && row.kind !== 'more'}>
                    <div
                      role="presentation"
                      class="px-2 pt-2 pb-1 text-xs text-ink-extra-muted"
                    >
                      {t('markdownEditor.databasePickerExisting')}
                    </div>
                  </Show>
                  <PickerRow
                    id={optionId(index())}
                    row={row}
                    selected={highlight() === index()}
                    onHover={() => setHighlight(index())}
                    onActivate={() => activate(row, index())}
                  />
                </>
              )}
            </For>
            <Switch>
              <Match when={databases.isPending}>
                <div
                  role="presentation"
                  class="px-2 pt-2 pb-1 text-xs text-ink-extra-muted"
                >
                  {t('markdownEditor.databasePickerExisting')}
                </div>
                <Skeleton.Root
                  label={t('markdownEditor.databasePickerLoading')}
                >
                  <For each={Array.from({ length: FIRST_PAGE })}>
                    {() => (
                      <div class="flex h-8 items-center px-2">
                        <Skeleton.Line size="sm" width="1/2" />
                      </div>
                    )}
                  </For>
                </Skeleton.Root>
              </Match>
              <Match when={databases.isError && !databases.data}>
                <div class="px-2 py-1.5 text-xs text-ink-muted">
                  {t('markdownEditor.databasePickerLoadFailed')}
                </div>
              </Match>
            </Switch>
          </div>
        </div>
      </Layer>
    </ScopedPortal>
  );
}

function PickerRow(props: {
  id: string;
  row: DatabasePickerRow;
  selected: boolean;
  onHover: () => void;
  onActivate: () => void;
}) {
  return (
    <div
      id={props.id}
      role="option"
      aria-selected={props.selected}
      class="flex h-8 shrink-0 items-center gap-2 rounded-md px-2 text-sm"
      classList={{ 'bg-ink/5': props.selected }}
      onPointerDown={(event) => event.preventDefault()}
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={() => {
        if (!props.selected) props.onHover();
      }}
      onClick={() => props.onActivate()}
    >
      {match(props.row)
        .with({ kind: 'new' }, (row) => (
          <>
            <PlusIcon class="size-4 shrink-0 text-ink-extra-muted" />
            <span class="min-w-0 flex-1 truncate text-ink">
              {row.name
                ? t('markdownEditor.databasePickerCreateNamed', {
                    name: row.name,
                  })
                : t('markdownEditor.databasePickerNewEmpty')}
            </span>
            <Show when={props.selected}>
              <span aria-hidden="true" class="text-xs text-ink-extra-muted">
                ↵
              </span>
            </Show>
          </>
        ))
        .with({ kind: 'existing' }, (row) => (
          <>
            <EntityIcon
              targetType="database"
              size="xs"
              class="shrink-0 text-ink-muted"
            />
            <span class="min-w-0 flex-1 truncate text-ink">{row.name}</span>
            <Show when={row.location}>
              <span class="max-w-[40%] shrink-0 truncate text-xs text-ink-muted">
                {row.location}
              </span>
            </Show>
          </>
        ))
        .with({ kind: 'more' }, () => (
          <span class="text-ink-muted">
            {t('markdownEditor.databasePickerShowMore')}
          </span>
        ))
        .exhaustive()}
    </div>
  );
}
