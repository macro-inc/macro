import { isMobile } from '@core/mobile/isMobile';
import { swallowRestOfTap } from '@core/mobile/swallowRestOfTap';
import { fireAndForget } from '@core/util/fireAndForget';
import OpenIcon from '@icon/system/regular/arrows-out-simple.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import EmptyIcon from '@icon/system/regular/circle-dashed.svg';
import GripIcon from '@icon/system/regular/dots-six-vertical.svg';
import DotsIcon from '@icon/system/regular/dots-three.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { TagDot } from '@property/tags/TagDot';
import type { DatabaseOpsError } from '@service-storage/databases';
import type { ViewLayout } from '@service-storage/generated/schemas/viewLayout';
import { Key } from '@solid-primitives/keyed';
import { Button } from '@ui/components/Button';
import { Dropdown } from '@ui/components/Dropdown';
import type { Result } from 'neverthrow';
import type { JSX } from 'solid-js';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  onCleanup,
  Show,
} from 'solid-js';
import { KanbanHandle } from '../../../components/kanban/kanban';
import { KanbanBoard } from '../../../components/kanban/kanban-board';
import type {
  KanbanBoardColumn,
  KanbanBoardControls,
} from '../../../components/kanban/kanban-board-types';
import type {
  Board,
  LaneKey,
} from '../../../lib/core/database-sql/generated/types';
import { isEditableInput } from '../../../lib/core/util/isEditableInput';
import type { DatabaseEntityType } from '../core/column-inference';
import {
  type DatabaseOption,
  type DatabaseViewColumn,
  databaseCellValues,
  isOptionColumn,
} from '../core/database-view';
import {
  cellMention,
  cellTitle,
  type DatabaseRow,
  formatCellValue,
  isWritableText,
  rowValue,
} from '../core/table';
import { cardTitleColumn, laneId, laneLabel } from '../core/views';
import { BoardLaneHeader } from './board-lane-header';
import type { DatabaseTableProps } from './database-table';
import { isOnLink } from './grid-cell';
import { NewBoardGroup } from './new-board-group';
import { PropertyIcon } from './property-icon';
import { RowName } from './row-name';
import { SelectPill } from './select-pill';

/** A new board group's option, added or refused. */
type DatabaseGroupAdded = Result<void, DatabaseOpsError>;

type BoardLayout = Extract<ViewLayout, { kind: 'board' }>;

/** One lane as the board draws it: its key as one string, the lane, and its option when it is an option's. */
type BoardGroup = {
  key: string;
  lane: LaneKey;
  option: DatabaseOption | null;
  label: string;
  rows: DatabaseRow[];
};

type DatabaseBoardProps = {
  /** The view's rows, which the board's lanes name by id. */
  rows: DatabaseRow[];
  columns: DatabaseViewColumn[];
  board: Board;
  layout: BoardLayout;
  renderCell?: DatabaseTableProps['renderCell'];
  renderTextValue?: (value: string) => JSX.Element;
  renderLinkValue?: (url: string) => JSX.Element;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
  groupColumn: DatabaseViewColumn;
  canEdit: boolean;
  rowPending: (rowId: string) => boolean;
  createPending?: (intentId: string) => boolean;
  createComplete?: (intentId: string) => boolean;
  onOpen: (rowId: string) => void;
  /**
   * A card dropped into `lane` in front of `next`, or last there without one;
   * resolves whether it moved, once the move is saved, refused or called off.
   */
  onMove?: (rowId: string, lane: LaneKey, next?: string) => Promise<boolean>;
  /** The lanes, every one, in their new order. */
  onLaneOrderChange?: (order: LaneKey[]) => void;
  onHideLane?: (lane: LaneKey) => void;
  /** Resolves whether the record was saved. `open` asks to show it once it is. Absent where none may be started. */
  onCreate?: (
    lane: LaneKey,
    title: string,
    intentId: string,
    options?: { open: true }
  ) => Promise<boolean>;
  /** Starts a record in `lane` in the host's form in place of an inline card. */
  onCompose?: (lane: LaneKey) => void;
  onAddGroup?: (label: string) => Promise<DatabaseGroupAdded>;
  /** Hands the host a way to start a card, as the toolbar's New record does. */
  controlsRef?: (controls: DatabaseBoardControls) => void;
};

export type DatabaseBoardControls = {
  /** Starts an inline card in the first lane that takes records, unless unmounted. */
  addCard: () => boolean;
  /** Focuses a card's Move button, bringing the card into view first, when nothing else has focus. */
  focusCard: (rowId: string) => void;
};

/** How long a card being scrolled to may take to mount and still take focus. */
const FOCUS_MOVE_WAIT_MS = 1000;

/** Whether focus has nowhere to be, as when its element left the page. */
const focusLost = () =>
  !document.activeElement || document.activeElement === document.body;

/** A card being typed into a lane, or saving there, before its record exists. */
type CardDraft = {
  id: string;
  lane: string;
  title: string;
  saving: boolean;
};

/** After Enter, a new card follows; after Shift+Enter, the record opens; after blur, neither. */
type DraftSubmission = 'next' | 'open' | 'stay';

export function DatabaseBoard(props: DatabaseBoardProps) {
  let boardControls: KanbanBoardControls | undefined;
  let focusDraft: string | undefined;
  /** The card whose Move button takes focus once it is on the page, until when. */
  let focusMove: { rowId: string; until: number } | undefined;
  const moveButtons = new Map<string, HTMLElement>();
  const lanes = createMemo((): BoardGroup[] => {
    const rows = new Map(props.rows.map((row) => [row.rowId, row]));
    return props.board.lanes
      .filter((lane) => !lane.hidden && lane.key.kind !== 'none')
      .map((lane) => {
        const key = lane.key;
        const option =
          key.kind === 'option'
            ? (props.groupColumn.options.find((entry) => entry.id === key.id) ??
              null)
            : null;
        return {
          key: laneId(key),
          lane: key,
          option,
          label: laneLabel(props.groupColumn, key),
          rows: lane.cards.flatMap((id) => {
            const row = rows.get(id);
            return row ? [row] : [];
          }),
        };
      });
  });
  const columns = createMemo((): KanbanBoardColumn[] =>
    lanes().map((group) => ({
      id: group.key,
      label: `${group.label} lane`,
      itemIds: group.rows.map((row) => row.rowId),
    }))
  );
  const groupsById = createMemo(
    () => new Map(lanes().map((group) => [group.key, group]))
  );
  const laneOf = (key: string): LaneKey =>
    lanes().find((lane) => lane.key === key)?.lane ?? { kind: 'none' };
  const [announcement, setAnnouncement] = createSignal<{
    /** The record's name as its card read when it moved, if it had one. */
    name: string | undefined;
    lane: string;
  }>();
  const cardNames = new Map<string, HTMLElement>();
  const draftPrefix = createUniqueId();
  let draftSequence = 0;
  const [drafts, setDrafts] = createSignal<CardDraft[]>([]);
  const draftElements = new Map<string, HTMLElement>();
  const newButtons = new Map<string, HTMLElement>();
  const titleField = () => cardTitleColumn(props.layout, props.columns);
  const canSetTitle = () => isWritableText(titleField());
  const canMove = () =>
    props.canEdit && props.groupColumn.writable && !!props.onMove;
  const canAdd = () => canMove() && !!props.onCreate;
  const isSaving = (draft: CardDraft) =>
    draft.saving || Boolean(props.createPending?.(draft.id));
  const laneDrafts = (lane: string) =>
    drafts().filter(
      (draft) => draft.lane === lane && !props.createComplete?.(draft.id)
    );
  const updateDraft = (id: string, change: Partial<CardDraft>) =>
    setDrafts((drafts) =>
      drafts.map((draft) => (draft.id === id ? { ...draft, ...change } : draft))
    );
  const removeDraft = (id: string) => {
    if (focusDraft === id) focusDraft = undefined;
    draftElements.delete(id);
    setDrafts((drafts) => drafts.filter((draft) => draft.id !== id));
  };
  function startDraft(lane: string) {
    if (props.onCompose) {
      props.onCompose(laneOf(lane));
      return;
    }
    const open = laneDrafts(lane).find(
      (draft) => !isSaving(draft) && !draft.title.trim()
    );
    const id = open?.id ?? `${draftPrefix}:${++draftSequence}`;
    focusDraft = id;
    if (!open)
      setDrafts((drafts) => [
        ...drafts.filter((draft) => !props.createComplete?.(draft.id)),
        { id, lane, title: '', saving: false },
      ]);
    boardControls?.revealFooter(lane);
    const element = draftElements.get(id);
    if (element?.isConnected) {
      focusDraft = undefined;
      element.focus();
      element.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    }
  }
  function cancelDraft(id: string, returnFocus: boolean) {
    const draft = drafts().find((draft) => draft.id === id);
    if (!draft || isSaving(draft)) return;
    removeDraft(id);
    if (returnFocus) newButtons.get(draft.lane)?.focus();
  }
  async function submitDraft(id: string, submission: DraftSubmission) {
    const draft = drafts().find((draft) => draft.id === id);
    if (!draft || isSaving(draft)) return;
    const title = draft.title.trim();
    if (canSetTitle() && !title && submission !== 'open') {
      cancelDraft(id, submission === 'next');
      return;
    }
    updateDraft(id, { saving: true });
    if (submission === 'next') startDraft(draft.lane);
    const saved = await props.onCreate?.(
      laneOf(draft.lane),
      title,
      id,
      ...(submission === 'open' ? [{ open: true } as const] : [])
    );
    if (saved) removeDraft(id);
    else updateDraft(id, { saving: false });
  }
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  function focusMoveButton(button: HTMLElement) {
    button.focus({ preventScroll: true });
    // A phone stays on the lane it shows.
    if (isMobile()) return;
    const nearest = { block: 'nearest', inline: 'nearest' } as const;
    // The whole card, then its Move button should the card be taller than its lane.
    button.closest('[data-kanban-card]')?.scrollIntoView?.(nearest);
    button.scrollIntoView?.(nearest);
  }
  const laneHolding = (rowId: string) =>
    lanes().find((lane) => lane.rows.some((row) => row.rowId === rowId));
  function focusCard(rowId: string) {
    if (disposed || !focusLost()) return;
    const button = moveButtons.get(rowId);
    if (button?.isConnected) {
      focusMove = undefined;
      focusMoveButton(button);
      return;
    }
    const lane = laneHolding(rowId);
    if (!lane || isMobile()) return;
    focusMove = { rowId, until: performance.now() + FOCUS_MOVE_WAIT_MS };
    boardControls?.revealCard(lane.key, rowId);
  }
  /** Follows a card whose focused Move button unmounted, if it left `lane` for another. */
  function followCard(rowId: string, lane: string) {
    if (disposed) return;
    const now = laneHolding(rowId);
    if (now && now.key !== lane) focusCard(rowId);
  }
  props.controlsRef?.({
    focusCard,
    addCard: () => {
      const lane =
        disposed ||
        !props.canEdit ||
        !props.groupColumn.writable ||
        !props.onCreate
          ? undefined
          : lanes()[0];
      if (!lane) return false;
      startDraft(lane.key);
      return true;
    },
  });
  function move(rowId: string, lane: BoardGroup, next?: string) {
    const row = props.rows.find((row) => row.rowId === rowId);
    if (!row || !canMove()) return;
    // Read the name first: the move can replace the card, and a new card's
    // company or person name loads again.
    const shown = cardNames.get(rowId);
    const name = (shown?.isConnected && spokenText(shown)) || undefined;
    const label = lane.label;
    const moved = props.onMove?.(rowId, lane.lane, next);
    if (moved) fireAndForget(announceOnceMoved(moved, name, label), 'database');
  }
  async function announceOnceMoved(
    moved: Promise<boolean>,
    name: string | undefined,
    lane: string
  ) {
    if ((await moved) && !disposed) setAnnouncement({ name, lane });
  }
  function reorder(from: string, to: string, edge?: 'before' | 'after') {
    if (from === to || !props.onLaneOrderChange) return;
    const order = props.board.lanes.map((lane) => laneId(lane.key));
    const source = order.indexOf(from);
    const target = order.indexOf(to);
    if (source < 0 || target < 0) return;
    order.splice(source, 1);
    const insertion =
      order.indexOf(to) +
      ((edge ?? (source < target ? 'after' : 'before')) === 'after' ? 1 : 0);
    if (insertion === source) return;
    order.splice(insertion, 0, from);
    props.onLaneOrderChange(
      order.flatMap((key) => {
        const lane = props.board.lanes.find(
          (entry) => laneId(entry.key) === key
        );
        return lane ? [lane.key] : [];
      })
    );
  }
  return (
    <div class="flex min-h-0 min-w-0 flex-1 flex-col [&_button:focus-visible]:ring-2 [&_button:focus-visible]:ring-ink/50">
      <p class="sr-only" role="status" aria-live="polite">
        {/* A new node per move, so a repeat of the same words is still announced. */}
        <Show when={announcement()} keyed>
          {(moved) => (
            <span>
              {moved.name
                ? `${moved.name} moved to ${moved.lane}.`
                : `Moved to ${moved.lane}.`}
            </span>
          )}
        </Show>
      </p>
      <KanbanBoard.Root
        mode="ordered"
        columns={columns()}
        animationScope={JSON.stringify([
          props.groupColumn.id,
          props.layout.title,
          props.layout.cardFields,
        ])}
        controlsRef={(controls) => {
          boardControls = controls;
        }}
        canMove={(drop) =>
          props.rows.some((row) => row.rowId === drop.id) &&
          lanes().some((lane) => lane.key === drop.toLane) &&
          canMove()
        }
        onDrop={(drop) => {
          if (drop.kind === 'lane') {
            reorder(drop.fromLane, drop.toLane, drop.edge);
            return;
          }
          const target = lanes().find((lane) => lane.key === drop.toLane);
          if (target) move(drop.id, target, drop.beforeId);
        }}
      >
        <KanbanBoard.Columns
          aria-label={`Board grouped by ${props.groupColumn.name}`}
          endColumn={
            props.canEdit && props.groupColumn.writable && props.onAddGroup
              ? () => (
                  <NewBoardGroup
                    column={props.groupColumn}
                    onSave={props.onAddGroup!}
                  />
                )
              : undefined
          }
        >
          {(column) => (
            <Show when={groupsById().get(column().id)}>
              {(group) => (
                <BoardLane
                  group={group()}
                  {...props}
                  groups={lanes()}
                  drafts={canAdd() ? laneDrafts(group().key) : []}
                  canSetTitle={canSetTitle()}
                  titlePlaceholder={titleField()?.name ?? 'Record title'}
                  acceptsRecords={canMove()}
                  canAdd={canAdd()}
                  canMove={canMove()}
                  isSaving={isSaving}
                  onStartDraft={() => startDraft(group().key)}
                  onDraftInput={(id, title) => updateDraft(id, { title })}
                  onSubmitDraft={(id, submission) =>
                    fireAndForget(submitDraft(id, submission), 'database')
                  }
                  onCancelDraft={cancelDraft}
                  draftRef={(id, element) => {
                    draftElements.set(id, element);
                    queueMicrotask(() => {
                      if (focusDraft !== id || !element.isConnected) return;
                      focusDraft = undefined;
                      element.focus();
                      element.scrollIntoView?.({
                        block: 'nearest',
                        inline: 'nearest',
                      });
                    });
                  }}
                  newButtonRef={(element) =>
                    newButtons.set(group().key, element)
                  }
                  onMoveCard={(rowId, lane) => move(rowId, lane)}
                  cardNameRef={(rowId, element) => {
                    cardNames.set(rowId, element);
                    onCleanup(() => {
                      if (cardNames.get(rowId) === element)
                        cardNames.delete(rowId);
                    });
                  }}
                  moveButtonRef={(rowId, element) => {
                    const lane = group().key;
                    moveButtons.set(rowId, element);
                    if (focusMove?.rowId === rowId)
                      queueMicrotask(() => {
                        const pending = focusMove;
                        if (pending?.rowId !== rowId || !element.isConnected)
                          return;
                        focusMove = undefined;
                        if (performance.now() <= pending.until && focusLost())
                          focusMoveButton(element);
                      });
                    onCleanup(() => {
                      if (moveButtons.get(rowId) === element)
                        moveButtons.delete(rowId);
                      // A moved card leaves its lane for another: focus on its
                      // Move button, or in the menu open from it, follows it.
                      // A card scrolled out of view stays in its lane.
                      if (
                        element === document.activeElement ||
                        element.getAttribute('aria-expanded') === 'true'
                      )
                        queueMicrotask(() => followCard(rowId, lane));
                    });
                  }}
                  onReorder={(direction) => {
                    const index = lanes().findIndex(
                      (item) => item.key === group().key
                    );
                    const target =
                      lanes()[index + (direction === 'left' ? -1 : 1)];
                    if (target) reorder(group().key, target.key);
                  }}
                />
              )}
            </Show>
          )}
        </KanbanBoard.Columns>
      </KanbanBoard.Root>
    </div>
  );
}

function BoardLane(
  props: Omit<DatabaseBoardProps, 'onMove'> & {
    group: BoardGroup;
    groups: BoardGroup[];
    drafts: CardDraft[];
    canSetTitle: boolean;
    titlePlaceholder: string;
    acceptsRecords: boolean;
    canAdd: boolean;
    canMove: boolean;
    isSaving: (draft: CardDraft) => boolean;
    onStartDraft: () => void;
    onDraftInput: (id: string, title: string) => void;
    onSubmitDraft: (id: string, submission: DraftSubmission) => void;
    onCancelDraft: (id: string, returnFocus: boolean) => void;
    draftRef: (id: string, element: HTMLElement) => void;
    newButtonRef: (element: HTMLElement) => void;
    onReorder: (direction: 'left' | 'right') => void;
    onMoveCard: (rowId: string, lane: BoardGroup) => void;
    cardNameRef: (rowId: string, element: HTMLElement) => void;
    moveButtonRef: (rowId: string, element: HTMLElement) => void;
  }
) {
  const hasOpenDraft = () =>
    props.drafts.some((draft) => !props.isSaving(draft));
  const savingCount = () => props.drafts.filter(props.isSaving).length;
  return (
    <KanbanBoard.Column
      canReorder={!!props.onLaneOrderChange}
      onKeyDown={(event) => {
        // "n" adds a card to the lane holding focus, as Enter does on its header.
        if (
          event.key !== 'n' ||
          event.ctrlKey ||
          event.metaKey ||
          event.altKey ||
          event.shiftKey ||
          !props.canAdd ||
          !(event.target instanceof Element) ||
          !event.currentTarget.contains(event.target) ||
          isEditableInput(event.target)
        )
          return;
        event.preventDefault();
        props.onStartDraft();
      }}
    >
      <KanbanBoard.Header>
        <KanbanHandle
          label={
            props.onLaneOrderChange
              ? `Reorder ${props.group.label} lane`
              : `${props.group.label} lane`
          }
          class="flex min-h-7 min-w-0 w-full items-center gap-2 rounded outline-none focus-visible:ring-2 focus-visible:ring-ink/50"
          onKeyDown={
            props.onLaneOrderChange || props.canAdd
              ? (event) => {
                  if (event.target !== event.currentTarget) return;
                  if (
                    props.onLaneOrderChange &&
                    event.altKey &&
                    (event.key === 'ArrowLeft' || event.key === 'ArrowRight')
                  ) {
                    event.preventDefault();
                    event.stopPropagation();
                    props.onReorder(
                      event.key === 'ArrowLeft' ? 'left' : 'right'
                    );
                  } else if (props.canAdd && event.key === 'Enter') {
                    event.preventDefault();
                    props.onStartDraft();
                  }
                }
              : undefined
          }
        >
          <BoardLaneHeader
            column={props.groupColumn}
            option={props.group.option}
            label={props.group.label}
            count={props.group.rows.length + savingCount()}
            canEdit={props.canEdit}
            icon={<LaneIcon group={props.group} column={props.groupColumn} />}
            onHide={
              props.onHideLane
                ? () => props.onHideLane?.(props.group.lane)
                : undefined
            }
            onAdd={props.canAdd ? props.onStartDraft : undefined}
          >
            <LaneHeading
              group={props.group}
              renderMentionValue={props.renderMentionValue}
            />
          </BoardLaneHeader>
        </KanbanHandle>
      </KanbanBoard.Header>
      <KanbanBoard.Cards
        itemsLabel="records"
        empty={
          <Show when={!props.drafts.length}>
            <p class="px-2 py-6 text-center text-xs text-ink-extra-muted">
              {props.acceptsRecords ? 'Drop a record here' : 'No records'}
            </p>
          </Show>
        }
        footer={
          <div class="flex flex-col gap-3 pt-3">
            <Key each={props.drafts} by="id">
              {(draft) => (
                <NewBoardCard
                  title={draft().title}
                  titlePlaceholder={props.titlePlaceholder}
                  icon={
                    <LaneIcon group={props.group} column={props.groupColumn} />
                  }
                  canSetTitle={props.canSetTitle}
                  saving={props.isSaving(draft())}
                  ref={(element) => props.draftRef(draft().id, element)}
                  onInput={(title) => props.onDraftInput(draft().id, title)}
                  onSubmit={(submission) =>
                    props.onSubmitDraft(draft().id, submission)
                  }
                  onCancel={(returnFocus) =>
                    props.onCancelDraft(draft().id, returnFocus)
                  }
                />
              )}
            </Key>
            <Show when={props.canAdd && !hasOpenDraft()}>
              <Button
                ref={props.newButtonRef}
                variant="ghost"
                size="lg"
                aria-label="New record"
                class="justify-start"
                onClick={props.onStartDraft}
              >
                <PlusIcon class="size-3.5" />
                New
              </Button>
            </Show>
          </div>
        }
      >
        {(id) => (
          <Show when={props.group.rows.find((row) => row.rowId === id)}>
            {(row) => (
              <BoardCard
                row={row()}
                laneId={props.group.key}
                columns={props.columns}
                titleColumn={cardTitleColumn(props.layout, props.columns)}
                cardFields={props.layout.cardFields}
                renderCell={props.renderCell}
                renderTextValue={props.renderTextValue}
                renderLinkValue={props.renderLinkValue}
                renderMentionValue={props.renderMentionValue}
                groupColumn={props.groupColumn}
                groups={props.groups}
                canEdit={props.canMove}
                pending={props.rowPending(row().rowId)}
                onOpen={props.onOpen}
                onMove={props.onMoveCard}
                nameRef={(element) => props.cardNameRef(row().rowId, element)}
                moveRef={(element) => props.moveButtonRef(row().rowId, element)}
              />
            )}
          </Show>
        )}
      </KanbanBoard.Cards>
    </KanbanBoard.Column>
  );
}

function LaneIcon(props: { group: BoardGroup; column: DatabaseViewColumn }) {
  return (
    <span
      aria-hidden="true"
      class="flex size-4 shrink-0 items-center justify-center"
    >
      <Show
        when={props.group.lane.kind !== 'none'}
        fallback={<EmptyIcon class="size-4 text-ink-muted" />}
      >
        <Show
          when={props.group.option || props.column.dataType === 'TAG'}
          fallback={
            <PropertyIcon
              type={props.column.dataType}
              entityType={props.column.specificEntityType}
              percentage={!!props.column.percentage}
              class="size-4 text-ink-muted"
            />
          }
        >
          <TagDot
            color={props.group.option?.color ?? undefined}
            class="size-2.5"
          />
        </Show>
      </Show>
    </span>
  );
}

function LaneHeading(props: {
  group: BoardGroup;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
}) {
  const person = () => {
    const lane = props.group.lane;
    const render = props.renderMentionValue;
    return lane.kind === 'user' && render ? { id: lane.id, render } : undefined;
  };
  return (
    <KanbanBoard.ColumnLabel title={props.group.label}>
      <Show when={person()} fallback={props.group.label}>
        {(shown) => shown().render(shown().id, 'USER')}
      </Show>
    </KanbanBoard.ColumnLabel>
  );
}

/** A lane's name: its option's pill, its person's mention, or the empty lane's muted pill. */
function LanePill(props: {
  group: BoardGroup;
  column: DatabaseViewColumn;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
}) {
  const person = () => {
    const lane = props.group.lane;
    const render = props.renderMentionValue;
    return lane.kind === 'user' && render ? { id: lane.id, render } : undefined;
  };
  return (
    <Show
      when={person()}
      fallback={
        <SelectPill
          label={props.group.label}
          column={props.column}
          empty={props.group.lane.kind === 'none'}
        />
      }
    >
      {(shown) => (
        <span class="min-w-0 truncate text-xs">
          {shown().render(shown().id, 'USER')}
        </span>
      )}
    </Show>
  );
}

/**
 * An element's text without the parts a person does not hear as its name: an
 * avatar's initials, hidden text, or a placeholder still loading.
 */
function spokenText(element: Element): string {
  const parts: string[] = [];
  const walk = (node: Node) => {
    if (node.nodeType === Node.TEXT_NODE) parts.push(node.textContent ?? '');
    else if (
      node instanceof Element &&
      node.getAttribute('aria-hidden') !== 'true' &&
      node.getAttribute('aria-busy') !== 'true' &&
      !node.hasAttribute('hidden')
    )
      node.childNodes.forEach(walk);
  };
  element.childNodes.forEach(walk);
  return parts.join('').replace(/\s+/g, ' ').trim();
}

function BoardCard(props: {
  row: DatabaseRow;
  laneId: string;
  columns: DatabaseViewColumn[];
  /** The column the card is titled by. */
  titleColumn: DatabaseViewColumn | undefined;
  /** The columns the card shows under its title, in order, when they hold something. */
  cardFields: string[];
  renderCell?: DatabaseTableProps['renderCell'];
  renderTextValue?: (value: string) => JSX.Element;
  renderLinkValue?: (url: string) => JSX.Element;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
  groupColumn: DatabaseViewColumn;
  groups: BoardGroup[];
  canEdit: boolean;
  pending: boolean;
  onOpen: (rowId: string) => void;
  onMove: (rowId: string, lane: BoardGroup) => void;
  /** The element holding the record's name as the card shows it. */
  nameRef: (element: HTMLElement) => void;
  moveRef: (element: HTMLElement) => void;
}) {
  const title = () => cellTitle(props.row, props.titleColumn);
  // The card's controls are named by the record's name as the card shows it,
  // which for a company or person only its rendered mention holds.
  const ids = createUniqueId();
  const nameId = `${ids}-name`;
  const namedBy = (control: string) => `${ids}-${control} ${nameId}`;
  const renderedTitle = (): JSX.Element => {
    const column = props.titleColumn;
    const value = column ? rowValue(props.row, column.id) : null;
    if (!column || value === null || value === '') return 'Unnamed';
    const mention = cellMention(props.row, column);
    if (mention && props.renderMentionValue)
      return props.renderMentionValue(mention.id, mention.entityType);
    if (isWritableText(column) && props.renderTextValue)
      return props.renderTextValue(String(value));
    if (column.dataType === 'LINK' && props.renderLinkValue)
      return props.renderLinkValue(String(value));
    return title();
  };
  const metadata = () =>
    props.cardFields.flatMap((id) => {
      const column = props.columns.find((entry) => entry.id === id);
      return column &&
        column.id !== props.titleColumn?.id &&
        (props.renderCell || rowValue(props.row, column.id) !== null)
        ? [column]
        : [];
    });
  return (
    <KanbanBoard.Card
      id={props.row.rowId}
      canDrag={props.canEdit}
      pending={props.pending}
    >
      <div
        class="grid grid-cols-[minmax(0,1fr)_auto] gap-x-2 p-3"
        data-card-grid
      >
        <KanbanBoard.CardHeader class="col-span-full grid-cols-subgrid p-0 last:pb-0">
          <Show
            when={props.renderCell && props.titleColumn}
            fallback={
              <button
                type="button"
                id={`${ids}-title`}
                class="min-w-0 break-words text-left text-sm font-medium leading-6 text-ink hover:underline"
                onClick={(event) => {
                  if (!isOnLink(event)) props.onOpen(props.row.rowId);
                }}
                aria-label="Open"
                aria-labelledby={namedBy('title')}
              >
                <span
                  id={nameId}
                  ref={props.nameRef}
                  role="heading"
                  aria-level={3}
                >
                  {renderedTitle()}
                </span>
              </button>
            }
          >
            {(column) => (
              <div
                class="min-w-0 text-sm font-medium leading-6 text-ink [&_[data-database-mention-label]]:whitespace-normal [&_[data-database-mention-label]]:break-words [&_[data-cell-text-editor]]:min-h-6 [&_[data-cell-text-editor]]:break-words [&_[data-cell-text-editor]]:border-0 [&_[data-cell-text-editor]]:bg-transparent [&_[data-cell-text-editor]]:p-0 [&_[data-cell-text-editor]]:text-sm [&_[data-cell-text-editor]]:font-medium [&_[data-cell-text-editor]]:leading-6 [&_[data-cell-text-editor]]:ring-0 [&_[data-cell-text-editor][aria-invalid=true]]:ring-1 [&_[data-cell-text-editor][aria-invalid=true]]:ring-failure"
                data-kanban-no-drag
              >
                {props.renderCell?.(() => props.row, column, { wrap: true })}
              </div>
            )}
          </Show>
          <div class="flex shrink-0 items-start">
            <KanbanBoard.CardActions>
              <Show when={props.renderCell}>
                <Button
                  size="icon-xs"
                  variant="ghost"
                  id={`${ids}-open`}
                  aria-label="Open"
                  aria-labelledby={namedBy('open')}
                  tooltip={{ content: `Open ${title()}`, disabled: true }}
                  class="touch:size-11"
                  title="Open record details"
                  onClick={() => props.onOpen(props.row.rowId)}
                >
                  <OpenIcon class="size-3.5" />
                  {/* Not `hidden`: a hidden name would also read out its icon, such as an avatar's initials. */}
                  <Show when={props.titleColumn}>
                    {(column) => (
                      <span id={nameId} ref={props.nameRef} class="sr-only">
                        <RowName
                          row={props.row}
                          column={column()}
                          renderMentionValue={props.renderMentionValue}
                        />
                      </span>
                    )}
                  </Show>
                </Button>
              </Show>
              <Show when={props.canEdit}>
                <Dropdown>
                  <Dropdown.Trigger
                    ref={props.moveRef}
                    variant="ghost"
                    size="icon-xs"
                    id={`${ids}-move`}
                    aria-label="Move"
                    aria-labelledby={namedBy('move')}
                    class="touch:size-11"
                    title="Move to another group"
                  >
                    <DotsIcon class="size-4" />
                  </Dropdown.Trigger>
                  <Dropdown.Content class="min-w-44">
                    <Dropdown.Group>
                      <Dropdown.GroupLabel>Move to</Dropdown.GroupLabel>
                      <Key each={props.groups} by="key">
                        {(group) => {
                          const current = () => group().key === props.laneId;
                          return (
                            <Dropdown.Item
                              disabled={current()}
                              onPointerUp={(event: PointerEvent) => {
                                // The menu picks on this pointerup; a tap's click
                                // follows after the menu and this card are gone.
                                if (
                                  event.pointerType !== 'mouse' &&
                                  event.button === 0 &&
                                  !current()
                                )
                                  swallowRestOfTap();
                              }}
                              onSelect={() =>
                                props.onMove(props.row.rowId, group())
                              }
                            >
                              <span class="flex-1">
                                <LanePill
                                  group={group()}
                                  column={props.groupColumn}
                                  renderMentionValue={props.renderMentionValue}
                                />
                              </span>
                              <Show when={current()}>
                                <CheckIcon class="size-3.5" />
                              </Show>
                            </Dropdown.Item>
                          );
                        }}
                      </Key>
                    </Dropdown.Group>
                  </Dropdown.Content>
                </Dropdown>
              </Show>
            </KanbanBoard.CardActions>
            <Show when={props.canEdit}>
              <KanbanHandle>
                <Button
                  size="icon-xs"
                  variant="ghost"
                  id={`${ids}-drag`}
                  aria-label="Drag"
                  aria-labelledby={namedBy('drag')}
                  tooltip={{ content: `Drag ${title()}`, disabled: true }}
                  class="size-6 touch:size-11 touch-none text-ink-muted"
                  title="Drag to another group, or use the Move menu"
                  tabindex={-1}
                >
                  <GripIcon class="size-4" />
                </Button>
              </KanbanHandle>
            </Show>
          </div>
        </KanbanBoard.CardHeader>
        <Show when={metadata().length}>
          <KanbanBoard.CardFields class="col-span-full grid grid-cols-1 gap-3 p-0 pt-3 [&_[data-cell-empty]]:text-ink-muted [&_[data-cell-empty]]:opacity-100">
            <Key each={metadata()} by="id">
              {(column) => (
                <div
                  class="flex min-w-0 flex-col gap-0.5 rounded has-[[aria-invalid=true]]:ring-1 has-[[aria-invalid=true]]:ring-failure"
                  data-card-field
                  title={`${column().name}: ${formatCellValue(column(), rowValue(props.row, column().id), props.row.cells)}`}
                  data-kanban-no-drag={props.renderCell ? '' : undefined}
                >
                  <span
                    class="truncate text-xs text-ink-extra-muted"
                    title={column().name}
                  >
                    {column().name}
                  </span>
                  <div
                    class="min-w-0 [&_[data-database-mention-label]]:whitespace-normal [&_[data-database-mention-label]]:break-words [&_[data-cell-text-editor]]:min-h-6 [&_[data-cell-text-editor]]:border-0 [&_[data-cell-text-editor]]:bg-transparent [&_[data-cell-text-editor]]:px-0 [&_[data-cell-text-editor]]:py-0.5 [&_[data-cell-text-editor]]:text-xs [&_[data-cell-text-editor]]:[font-weight:inherit] [&_[data-cell-text-editor]]:leading-5 [&_[data-cell-text-editor]]:ring-0"
                    classList={{
                      'font-medium': column().dataType === 'STRING',
                      // Reserve usable editor space even when the value is empty.
                      'min-w-16':
                        !!props.renderCell &&
                        (column().dataType === 'STRING' ||
                          column().dataType === 'NUMBER'),
                    }}
                    aria-label={column().name}
                  >
                    <Show
                      when={props.renderCell}
                      fallback={
                        <Show
                          when={isOptionColumn(column())}
                          fallback={
                            <span class="block break-words whitespace-normal text-xs text-ink-muted">
                              {formatCellValue(
                                column(),
                                rowValue(props.row, column().id),
                                props.row.cells
                              )}
                            </span>
                          }
                        >
                          <span class="flex min-w-0 flex-wrap gap-1">
                            <For
                              each={databaseCellValues(
                                rowValue(props.row, column().id),
                                column()
                              )}
                            >
                              {(value) => (
                                <SelectPill
                                  label={String(value)}
                                  column={column()}
                                />
                              )}
                            </For>
                          </span>
                        </Show>
                      }
                    >
                      {(render) =>
                        render()(() => props.row, column, {
                          preserveSize: true,
                          wrap: true,
                          emptyLabel: '—',
                        })
                      }
                    </Show>
                  </div>
                </div>
              )}
            </Key>
          </KanbanBoard.CardFields>
        </Show>
      </div>
    </KanbanBoard.Card>
  );
}

/** A card-shaped title field: Enter saves it, Escape or leaving it empty drops it. */
function NewBoardCard(props: {
  title: string;
  icon: JSX.Element;
  titlePlaceholder: string;
  canSetTitle: boolean;
  saving: boolean;
  ref: (element: HTMLElement) => void;
  onInput: (title: string) => void;
  onSubmit: (submission: DraftSubmission) => void;
  onCancel: (returnFocus: boolean) => void;
}) {
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      props.onCancel(true);
    } else if (event.key === 'Enter' && !event.isComposing) {
      event.preventDefault();
      props.onSubmit(event.shiftKey ? 'open' : 'next');
    }
  };
  return (
    <div class="rounded-lg border border-edge-muted bg-surface-3 shadow-sm">
      <KanbanBoard.CardHeader>
        <span class="flex size-6 items-center justify-center">
          {props.icon}
        </span>
        <Show
          when={!props.saving}
          fallback={
            <div role="status" aria-label="Saving new record">
              <p class="break-words text-[13px] font-medium leading-5 text-ink opacity-70">
                {props.title.trim() || 'Unnamed'}
              </p>
            </div>
          }
        >
          <Show
            when={props.canSetTitle}
            fallback={
              <button
                ref={props.ref}
                type="button"
                class="w-full text-left text-[13px] leading-5 text-ink-placeholder outline-none"
                onClick={() => props.onSubmit('open')}
                onKeyDown={(event) => {
                  if (event.key === 'Escape') onKeyDown(event);
                }}
                onBlur={() => props.onCancel(false)}
              >
                Add record
              </button>
            }
          >
            <textarea
              ref={props.ref}
              rows={1}
              aria-label="New record title"
              aria-description="Enter to add, Shift+Enter to add and open, Escape to cancel"
              placeholder={`${props.titlePlaceholder}…`}
              value={props.title}
              maxlength={2000}
              class="block w-full resize-none bg-transparent text-[13px] font-medium leading-5 text-ink outline-none field-sizing-content placeholder:font-normal placeholder:text-ink-placeholder"
              onInput={(event) => props.onInput(event.currentTarget.value)}
              onKeyDown={onKeyDown}
              onBlur={() => {
                // Switching windows is not leaving the card.
                if (!document.hasFocus()) return;
                if (props.title.trim()) props.onSubmit('stay');
                else props.onCancel(false);
              }}
            />
          </Show>
        </Show>
      </KanbanBoard.CardHeader>
    </div>
  );
}
