import { TimeRangeEditor } from '@app/components/date-time-range/time-range-editor';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import MinusIcon from '@icon/system/regular/minus.svg';
import { Popover } from '@kobalte/core/popover';
import { Tooltip } from '@kobalte/core/tooltip';
import { PropertyDateSelector } from '@property/editors/selectors/PropertyDateSelector';
import { Checkbox, InlineCheckbox } from '@ui/components/Checkbox';
import { Dropdown } from '@ui/components/Dropdown';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { CellTextEditorProps } from '../../../components/cell-text-editor/types';
import {
  startUiOperation,
  type UiOperation,
} from '../../../observability/ui-operation';
import { useOptionEditing } from '../context/option-editing';
import { fromCellDate, toCellDate } from '../core/cell-date';
import { cellTimeRange, toCellTimeRange } from '../core/cell-date-range';
import {
  type DatabaseEntityType,
  type DatabaseMention,
  inferDatabaseNumber,
  inferDatabasePercentage,
  parseMonetaryInput,
  percentagePointsText,
} from '../core/column-inference';
import {
  type DatabaseCellValue,
  type DatabaseViewColumn,
  databaseCellValues,
  isOptionColumn,
} from '../core/database-view';
import type {
  GridCellControl,
  GridCellEditorOptions,
} from '../core/grid-cell-editor';
import { canEditCell, formatCellValue } from '../core/table';
import { focusAdjacent } from './cell-focus';
import { OptionPicker } from './option-picker';
import { createPopupCellKeys, isComposingKey } from './popup-cell-keys';
import { SelectPill } from './select-pill';

export type DatabaseMentionPickerProps = {
  anchor?: HTMLElement;
  specificEntityType?: DatabaseEntityType;
  value: string | null;
  search: string;
  onSearchChange?: (search: string) => void;
  onSelect: (mention: DatabaseMention, direction?: 1 | -1) => void;
  onClose: (restoreFocus?: boolean) => void;
  /** Tab or Shift+Tab out of the picker without choosing, keeping the value. */
  onLeave?: (direction: 1 | -1) => void;
  /** Where the picker mounts in place of the page body. */
  mount?: HTMLElement;
};

export type DatabaseTextEditorProps = CellTextEditorProps & {
  inferType?: boolean;
  onInferMention?: (mention: DatabaseMention) => void;
};

/**
 * `property` fits a label and value list, such as a record's pipeline card:
 * 32px rows at regular weight, empty labels in placeholder ink, and values in
 * full ink where the viewer can edit. Grids and boards use `grid`.
 */
export type GridCellLayout = 'grid' | 'property';

export type GridCellProps = GridCellEditorOptions & {
  column: DatabaseViewColumn;
  value: DatabaseCellValue;
  canEdit: boolean;
  /** Other row values, including the denomination of monetary cells. */
  rowCells?: Record<string, DatabaseCellValue>;
  layout?: GridCellLayout;
  renderTextEditor?: (props: DatabaseTextEditorProps) => JSX.Element;
  renderTextValue?: (value: string) => JSX.Element;
  /** Shows a URL cell's value as a link that opens it. */
  renderLinkValue?: (url: string) => JSX.Element;
  renderMentionPicker?: (props: DatabaseMentionPickerProps) => JSX.Element;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
  onMention?: (mention: DatabaseMention) => Promise<boolean>;
  /** Click and Enter open the cell's mention instead of editing it; F2 and typing still edit. */
  onOpenMention?: (
    id: string,
    type: DatabaseEntityType,
    event?: MouseEvent | KeyboardEvent
  ) => void;
  /** Shift-clicking this openable mention opens it instead of extending a table cell range. */
  shiftOpensMention?: boolean;
  onWrite: (value: DatabaseCellValue) => Promise<boolean>;
  onAddOption: (label: string, value?: DatabaseCellValue) => Promise<boolean>;
};

/** What a cell renders: its inline editor, or one display per column kind. */
type GridCellKind =
  | 'editing'
  | 'boolean'
  | 'date'
  | 'select'
  | 'readonly-select'
  | 'text';

/** What a cell's display needs from its layout. */
type CellLook = {
  /** A property row: shorter, regular weight, empty labels at full strength. */
  property: boolean;
  /** Values in full ink, for a property row the viewer can edit. */
  ink: boolean;
  /** Text values in medium weight: a grid's, unless it asks for regular. */
  medium: boolean;
};

function cellLook(props: GridCellProps): CellLook {
  return {
    get property() {
      return props.layout === 'property';
    },
    get ink() {
      return props.layout === 'property' && props.canEdit;
    },
    get medium() {
      return props.layout !== 'property' && !props.regularWeight;
    },
  };
}

/** An unset value's label; a property row shows it in placeholder ink at full strength. */
function EmptyValue(props: {
  look: CellLook;
  class?: string;
  children: JSX.Element;
}) {
  return (
    <span
      data-cell-empty
      class={`${props.class ?? ''} ${props.look.property ? 'text-ink-placeholder' : 'opacity-40'}`}
    >
      {props.children}
    </span>
  );
}

/** A presentational cell. Writes, including new options, belong to its table controller. */
export function GridCell(props: GridCellProps) {
  const look = cellLook(props);
  const opening = createEditorMeasurement(() => props.column.dataType);
  const write = async (value: DatabaseCellValue) => {
    const operation = startUiOperation('database.cell.commit', {
      attributes: { 'database.column_type': props.column.dataType },
    });
    try {
      const saved = await operation.run(() => props.onWrite(value));
      operation.mark('write_completed');
      if (saved) operation.afterPaint();
      else operation.finish('error');
      return saved;
    } catch (error) {
      operation.finish('error');
      throw error;
    }
  };
  const isEntity = () =>
    props.column.dataType === 'ENTITY' && !props.column.isMultiSelect;
  // A Projects cell picks with the task Project field's picker, which has a
  // search field of its own, so the cell opens no text editor beside it.
  const picksWithOwnSearch = () =>
    isEntity() && props.column.specificEntityType === 'INITIATIVE';
  const editable = () =>
    props.canEdit &&
    canEditCell(props.column) &&
    (!isEntity() || (!!props.renderMentionPicker && !!props.onMention));
  const mentionsEnabled = () =>
    editable() &&
    !!props.renderMentionPicker &&
    !!props.onMention &&
    (isEntity() ||
      (props.column.dataType === 'STRING' && !!props.column.inferType));
  const [mentionOpen, setMentionOpen] = createSignal(false);
  const [mentionSearch, setMentionSearch] = createSignal('');
  const [selectedMention, setSelectedMention] = createSignal<MentionPreview>();
  const mentionPreview = () => {
    const preview = selectedMention();
    if (
      !preview ||
      (props.value !== preview.mention.id &&
        props.value !== preview.originalValue) ||
      (props.value === preview.mention.id &&
        isEntity() &&
        props.column.specificEntityType === preview.mention.entityType &&
        props.renderMentionValue)
    )
      return undefined;
    return preview;
  };
  const hasResolvedMentionLabel = () =>
    isEntity() && props.value !== null && !mentionPreview();
  const openMention = () => {
    const open = props.onOpenMention;
    const id = props.value;
    const type = props.column.specificEntityType;
    return open && isEntity() && typeof id === 'string' && type
      ? (event?: MouseEvent | KeyboardEvent) => open(id, type, event)
      : undefined;
  };
  let cell: HTMLDivElement | undefined;
  const isBoolean = () =>
    props.column.dataType === 'BOOLEAN' && !props.column.isMultiSelect;
  const isDate = () =>
    (props.column.dataType === 'DATE' ||
      props.column.dataType === 'DATE_RANGE') &&
    !props.column.isMultiSelect;
  const hasPopupEditor = () =>
    isOptionColumn(props.column) || (isDate() && editable());
  const startsEditing = Boolean(
    props.initialEdit && editable() && props.column.dataType === 'STRING'
  );
  const [editing, setEditing] = createSignal(startsEditing);
  const [draft, setDraft] = createSignal(
    startsEditing && props.value !== null
      ? numberEditorDraft(props.column, props.value)
      : ''
  );
  const [selectAll, setSelectAll] = createSignal(true);
  const cellKind = createMemo<GridCellKind>(() =>
    match({
      editing: editing() && !isEntity(),
      boolean: isBoolean(),
      date: isDate() && editable(),
      option: isOptionColumn(props.column),
      editable: editable(),
    })
      .with({ editing: true }, () => 'editing' as const)
      .with({ boolean: true }, () => 'boolean' as const)
      .with({ date: true }, () => 'date' as const)
      .with({ option: true, editable: true }, () => 'select' as const)
      .with({ option: true, editable: false }, () => 'readonly-select' as const)
      .with({ option: false }, () => 'text' as const)
      .exhaustive()
  );
  let trigger: HTMLElement | undefined;
  let booleanWrapper: HTMLDivElement | undefined;
  let focusEditor: (() => void) | undefined;
  let popupControl: GridCellControl | undefined;
  const [editorSize, setEditorSize] = createSignal<{
    width: number;
    height: number;
  }>();
  const editorStyle = () => {
    const size = props.preserveSize && editing() ? editorSize() : undefined;
    return size
      ? { width: `${size.width}px`, height: `${size.height}px` }
      : undefined;
  };
  const updateEditor = (seed?: string, selectAll = true) => {
    if (!editable()) return;
    setSelectedMention(undefined);
    if (isEntity()) {
      setMentionSearch(seed?.replace(/^@/, '') ?? '');
      setDraft(`@${seed?.replace(/^@/, '') ?? ''}`);
      setSelectAll(false);
      setEditing(!picksWithOwnSearch());
      setMentionOpen(true);
      return;
    }
    setSelectAll(seed === undefined && selectAll);
    setDraft(
      seed !== undefined
        ? seed
        : props.value === null
          ? ''
          : numberEditorDraft(props.column, props.value)
    );
    setEditing(true);
    if (
      !props.renderTextEditor &&
      mentionsEnabled() &&
      draft().startsWith('@')
    ) {
      setMentionSearch(draft().slice(1));
      setMentionOpen(true);
    }
  };
  const beginEdit = (seed?: string, event?: Event, selectAll = true) => {
    if (!editable()) return;
    if (props.preserveSize && !editing() && trigger) {
      const { width, height } = trigger.getBoundingClientRect();
      setEditorSize({ width, height });
    }
    opening.measure(() => updateEditor(seed, selectAll), event, !editing());
  };
  const updateDraft = (value: string) => {
    setDraft(value);
    if (
      mentionsEnabled() &&
      (isEntity() || (!props.renderTextEditor && value.startsWith('@')))
    ) {
      setMentionSearch(value.replace(/^@/, ''));
      setMentionOpen(true);
    }
  };
  const closeMention = (restoreFocus = true) => {
    setMentionOpen(false);
    if (isEntity()) setEditing(false);
    if (restoreFocus)
      queueMicrotask(() => (editing() ? focusEditor?.() : trigger?.focus()));
  };
  async function writeMention(
    onMention: (mention: DatabaseMention) => Promise<boolean>,
    preview: MentionPreview
  ) {
    await onMention(preview.mention);
    setSelectedMention((current) => {
      if (current !== preview) return current;
      if (
        props.value !== preview.originalValue &&
        props.value !== preview.mention.id
      )
        return undefined;
      return { mention: preview.mention, originalValue: props.value };
    });
  }
  const selectMention = (mention: DatabaseMention, direction?: 1 | -1) => {
    const onMention = props.onMention;
    if (!mentionsEnabled() || !onMention) return;
    const preview = {
      mention,
      originalValue: props.value,
    };
    setSelectedMention(preview);
    if (isEntity()) {
      // Close the picker first: removing the focused editor under an open menu
      // makes it close as if dismissed, and that takes focus back to the cell.
      setMentionOpen(false);
      setEditing(false);
    } else {
      // A text editor removed while the picker is open does not save its draft.
      setEditing(false);
      setMentionOpen(false);
    }
    fireAndForget(writeMention(onMention, preview), 'database');
    if (direction && props.onNavigate?.(direction)) return;
    queueMicrotask(() => {
      if (direction) focusAdjacent(trigger, direction);
      else trigger?.focus();
    });
  };
  const leaveMention = (direction: 1 | -1) => {
    setMentionOpen(false);
    setEditing(false);
    if (props.onNavigate?.(direction)) return;
    queueMicrotask(() => focusAdjacent(trigger, direction));
  };
  const finishEdit = (restoreFocus = true) => {
    setEditing(false);
    if (restoreFocus) queueMicrotask(() => trigger?.focus());
  };
  onMount(() =>
    props.onReady?.({
      focus: () => {
        if (editing()) focusEditor?.();
        else if (hasPopupEditor() && popupControl) popupControl.focus();
        else if (isBoolean() && !editable()) booleanWrapper?.focus();
        else trigger?.focus();
      },
      edit: (seed, options) => {
        if (!editable()) return;
        if (hasPopupEditor()) popupControl?.edit(seed);
        else if (props.column.dataType === 'BOOLEAN') trigger?.focus();
        else if (editing()) focusEditor?.();
        else beginEdit(seed, undefined, options?.selectAll);
      },
    })
  );
  onCleanup(() => props.onReady?.(undefined));

  const renderEditor = () => (
    <InlineEditor
      column={props.column}
      renderTextEditor={props.renderTextEditor}
      onInferMention={selectMention}
      originalValue={props.value}
      emptyLabel={props.emptyLabel}
      look={look}
      draft={draft()}
      selectAll={selectAll()}
      onDraft={updateDraft}
      mentionOpen={mentionOpen()}
      onMentionClose={closeMention}
      onWrite={write}
      onClose={finishEdit}
      onEditorReady={(focus) => {
        focusEditor = focus;
        props.onEditorReady?.(focus);
      }}
      onNavigateRow={
        props.onNavigateRow
          ? (direction) => {
              if (props.onNavigateRow?.(direction)) return true;
              queueMicrotask(() => trigger?.focus());
              return false;
            }
          : undefined
      }
      onNavigate={(direction) => {
        if (props.onNavigate?.(direction)) return true;
        const previousFocus = document.activeElement;
        queueMicrotask(() => {
          // Solid may still be replacing the input with its display trigger.
          // Do not take focus back if another control received it meanwhile.
          if (
            document.activeElement === previousFocus ||
            document.activeElement === document.body ||
            document.activeElement === trigger
          )
            focusAdjacent(
              editing() && previousFocus instanceof HTMLElement
                ? previousFocus
                : trigger,
              direction
            );
        });
        return true;
      }}
    />
  );

  return (
    <div
      ref={cell}
      class="relative grid min-w-0"
      style={editorStyle()}
      data-editing={editing() || undefined}
    >
      <Switch>
        <Match when={cellKind() === 'editing'}>{renderEditor()}</Match>
        <Match when={cellKind() === 'boolean'}>
          <BooleanCell
            column={props.column}
            value={props.value}
            emptyLabel={props.emptyLabel}
            look={look}
            editable={editable()}
            wrapperRef={(element) => {
              booleanWrapper = element;
            }}
            inputRef={(element) => {
              trigger = element;
            }}
            onNavigate={props.onNavigate}
            onWrite={write}
          />
        </Match>
        <Match when={cellKind() === 'date'}>
          <DateCell
            {...props}
            onWrite={write}
            onReady={(control) => {
              popupControl = control;
            }}
          />
        </Match>
        <Match when={cellKind() === 'select'}>
          <SelectCell
            {...props}
            onWrite={write}
            onReady={(control) => {
              popupControl = control;
            }}
          />
        </Match>
        <Match when={cellKind() === 'readonly-select'}>
          <div
            ref={(element) => {
              trigger = element;
            }}
            tabindex={-1}
            data-cell-display
            class="flex min-h-9 min-w-0 items-center px-2.5 py-1.5 outline-none focus-visible:ring-2 focus-visible:ring-ink/50"
            classList={{
              'min-h-8 font-normal': look.property,
              'text-ink': look.ink,
            }}
          >
            <Show
              when={databaseCellValues(props.value, props.column).some(
                (value) => value !== null
              )}
              fallback={<EmptyValue look={look}>{props.emptyLabel}</EmptyValue>}
            >
              <span class="flex min-w-0 flex-wrap gap-1">
                <For
                  each={databaseCellValues(props.value, props.column)
                    .filter((value) => value !== null)
                    .map(String)}
                >
                  {(value) => (
                    <SelectPill
                      label={value}
                      column={props.column}
                      ink={look.ink}
                    />
                  )}
                </For>
              </span>
            </Show>
          </div>
        </Match>
        <Match when={cellKind() === 'text'}>
          <div class="relative grid">
            {/* Keep the resolved label and its subscription alive while picking. */}
            <div
              class="grid"
              inert={isEntity() && editing()}
              classList={{ invisible: isEntity() && editing() }}
            >
              <TextCell
                rowCells={props.rowCells}
                column={props.column}
                value={props.value}
                emptyLabel={props.emptyLabel}
                wrap={props.wrap}
                look={look}
                editable={editable()}
                isEntity={isEntity()}
                mentionPreview={mentionPreview()}
                hasResolvedMentionLabel={hasResolvedMentionLabel()}
                renderTextValue={props.renderTextValue}
                renderLinkValue={props.renderLinkValue}
                renderMentionValue={props.renderMentionValue}
                ref={(element) => {
                  trigger = element;
                }}
                onNavigate={props.onNavigate}
                onOpen={openMention()}
                shiftOpens={Boolean(props.shiftOpensMention && openMention())}
                onBeginEdit={beginEdit}
                onClear={() => {
                  setSelectedMention(undefined);
                  fireAndForget(write(null), 'database');
                }}
              />
            </div>
            <Show when={isEntity() && editing()}>
              <div class="absolute inset-x-0 top-0">{renderEditor()}</div>
            </Show>
          </div>
        </Match>
      </Switch>
      <Show when={mentionOpen() && mentionsEnabled()}>
        {props.renderMentionPicker?.({
          get anchor() {
            return cell;
          },
          get specificEntityType() {
            return props.column.specificEntityType ?? undefined;
          },
          get value() {
            return isEntity() && typeof props.value === 'string'
              ? props.value
              : null;
          },
          get search() {
            return mentionSearch();
          },
          get mount() {
            return props.popupMount;
          },
          onSearchChange: (value) => {
            setMentionSearch(value);
            if (!isEntity()) setDraft(`@${value}`);
          },
          onSelect: selectMention,
          onClose: closeMention,
          get onLeave() {
            return isEntity() ? leaveMention : undefined;
          },
        })}
      </Show>
    </div>
  );
}

/** Tab leaves a cell through the grid when the grid navigates. */
function navigateOnTab(
  event: KeyboardEvent,
  onNavigate: ((direction: 1 | -1) => boolean) | undefined
) {
  if (event.key === 'Tab' && onNavigate?.(event.shiftKey ? -1 : 1)) {
    event.preventDefault();
    event.stopPropagation();
  }
}

/** Whether an event came from a link inside the element that handles it. */
export function isOnLink(event: Event & { currentTarget: Element }) {
  const link =
    event.target instanceof Element ? event.target.closest('a[href]') : null;
  return !!link && event.currentTarget.contains(link);
}

function isClearCellKey(event: KeyboardEvent) {
  return (
    (event.key === 'Delete' || event.key === 'Backspace') &&
    !event.ctrlKey &&
    !event.metaKey &&
    !event.altKey &&
    !isComposingKey(event)
  );
}

function BooleanCell(props: {
  column: DatabaseViewColumn;
  value: DatabaseCellValue;
  emptyLabel?: string;
  look: CellLook;
  editable: boolean;
  wrapperRef: (element: HTMLDivElement) => void;
  inputRef: (element: HTMLInputElement) => void;
  onNavigate?: (direction: 1 | -1) => boolean;
  onWrite: (value: DatabaseCellValue) => Promise<boolean>;
}) {
  let wrapper: HTMLDivElement | undefined;
  const showEmpty = () => props.value === null && !!props.emptyLabel;
  onMount(() => {
    const input = wrapper?.querySelector<HTMLInputElement>(
      'input[type="checkbox"]'
    );
    if (input) props.inputRef(input);
  });
  return (
    <Checkbox
      ref={(element: HTMLDivElement) => {
        wrapper = element;
        props.wrapperRef(element);
      }}
      tabindex={props.editable ? undefined : -1}
      data-cell-display
      class={`flex items-center outline-none focus-visible:ring-2 focus-visible:ring-ink/50 ${props.look.property ? 'min-h-8 px-2.5 font-normal' : 'min-h-9 px-3'} ${props.look.ink ? 'text-ink' : ''}`}
      checked={Boolean(props.value)}
      indeterminate={showEmpty()}
      readOnly={!props.editable}
      disabled={!props.editable}
      onChange={(checked) =>
        fireAndForget(props.onWrite(checked ? 1 : 0), 'database')
      }
      onKeyDown={(event: KeyboardEvent) => {
        if (props.editable && isClearCellKey(event)) {
          event.preventDefault();
          event.stopPropagation();
          fireAndForget(props.onWrite(null), 'database');
          return;
        }
        if (!isComposingKey(event)) navigateOnTab(event, props.onNavigate);
      }}
    >
      {/* CSS marks avoid a computed-style read per row while scrolling. */}
      <Checkbox.Control class="group">
        <CheckIcon class="hidden size-3 group-data-checked:block" />
        <MinusIcon class="hidden size-3 group-data-indeterminate:block" />
      </Checkbox.Control>
      <Checkbox.Label classList={{ 'sr-only': !showEmpty() }}>
        <Show when={showEmpty()} fallback={props.column.name}>
          <span class="sr-only">{props.column.name}: </span>
          <EmptyValue look={props.look}>{props.emptyLabel}</EmptyValue>
        </Show>
      </Checkbox.Label>
    </Checkbox>
  );
}

/**
 * What a cell shows, without its editors, focus handling or popups: rows
 * mounted mid-scroll render this until scrolling settles, because a full
 * `GridCell` costs more than a fast scroll leaves time for. Matches the
 * display each `GridCell` kind renders in the `grid` layout.
 */
export function GridCellPreview(props: {
  column: DatabaseViewColumn;
  value: DatabaseCellValue;
  /** Other row values, including the denomination of monetary cells. */
  rowCells?: Record<string, DatabaseCellValue>;
  canEdit: boolean;
  renderMentionValue?: GridCellProps['renderMentionValue'];
  /** Text shows on as many lines as it needs, as the live cell's does. */
  wrap?: boolean;
  /** Text in regular weight, as the live cell's `regularWeight` asks. */
  regularWeight?: boolean;
}) {
  const value = createMemo(() => props.value);
  const entityIds = createMemo(() => multiEntityIds(props.column, value()));
  const muted = () => !(props.canEdit && canEditCell(props.column));
  const kind = () =>
    match({
      boolean:
        props.column.dataType === 'BOOLEAN' && !props.column.isMultiSelect,
      option: isOptionColumn(props.column),
      // Scalar mentions defer their label lookup until the live cell mounts.
      mention:
        props.column.dataType === 'ENTITY' &&
        !props.column.isMultiSelect &&
        !props.column.relation,
      date:
        (props.column.dataType === 'DATE' ||
          props.column.dataType === 'DATE_RANGE') &&
        !props.column.isMultiSelect,
    })
      .with({ boolean: true }, () => 'boolean' as const)
      .with({ option: true }, () => 'option' as const)
      .with({ mention: true }, () => 'mention' as const)
      .with({ date: true }, () => 'date' as const)
      .with(
        { boolean: false, option: false, mention: false, date: false },
        () => 'text' as const
      )
      .exhaustive();
  return (
    <div class="relative grid min-w-0" aria-hidden="true">
      <Switch>
        <Match when={kind() === 'boolean'}>
          <span class="flex min-h-9 items-center px-3">
            <InlineCheckbox checked={Boolean(props.value)} size="md" />
          </span>
        </Match>
        <Match when={kind() === 'option'}>
          <span class="flex min-h-9 min-w-0 items-center px-2.5 py-1">
            <span class="flex min-w-0 flex-wrap gap-1">
              <For
                each={databaseCellValues(props.value, props.column)
                  .filter((value) => value !== null)
                  .map(String)}
              >
                {(value) => <SelectPill label={value} column={props.column} />}
              </For>
            </span>
          </span>
        </Match>
        <Match when={kind() === 'mention'}>
          <span class="flex min-h-9 items-center px-2.5">
            <Show when={props.value !== null}>
              <span class="h-2 w-1/2 rounded-full bg-hover" />
            </Show>
          </span>
        </Match>
        <Match when={entityIds()}>
          {(ids) => (
            <span class="flex min-h-9 min-w-0 items-center px-2.5 py-1.5 text-[13px] leading-5 text-ink-muted">
              <MultiEntityValue
                ids={ids()}
                entityType={props.column.specificEntityType}
                renderMentionValue={props.renderMentionValue}
              />
            </span>
          )}
        </Match>
        <Match when={kind() === 'date'}>
          <span class="flex min-h-9 min-w-0 items-center px-2.5 py-1.5 text-[13px] leading-5 whitespace-nowrap text-ink-muted">
            <span class="truncate">
              {formatCellValue(props.column, props.value, props.rowCells)}
            </span>
          </span>
        </Match>
        <Match when={kind() === 'text'}>
          <span
            class="flex min-h-9 min-w-0 items-center px-2.5 py-1.5 text-[13px] leading-5"
            classList={{
              'text-ink-muted': muted(),
              'font-medium':
                props.column.dataType === 'STRING' && !props.regularWeight,
            }}
          >
            <span
              classList={{
                truncate: !props.wrap,
                'min-w-0 wrap-break-word': props.wrap,
              }}
            >
              {formatCellValue(props.column, props.value, props.rowCells)}
            </span>
          </span>
        </Match>
      </Switch>
    </div>
  );
}

function multiEntityIds(
  column: DatabaseViewColumn,
  value: DatabaseCellValue
): string[] | undefined {
  if (column.dataType !== 'ENTITY' || !column.isMultiSelect || column.relation)
    return undefined;
  if (typeof value !== 'string') return [];

  return databaseCellValues(value, column).filter((id): id is string => {
    if (typeof id !== 'string' || !id.trim()) return false;
    // The shared parser falls back to the original value for a legacy scalar.
    // A broken JSON payload must not become an ID through that fallback.
    return id !== value || !/^[[{"]/.test(id.trimStart());
  });
}

function MultiEntityValue(props: {
  ids: string[];
  entityType: DatabaseViewColumn['specificEntityType'];
  renderMentionValue?: GridCellProps['renderMentionValue'];
}) {
  return (
    <Show
      keyed
      when={props.renderMentionValue && props.entityType}
      fallback={<span class="truncate">{props.ids.join(', ')}</span>}
    >
      {(type) => (
        <span class="flex min-w-0 flex-wrap gap-x-2 gap-y-1">
          <For each={props.ids}>
            {(id) => <>{props.renderMentionValue?.(id, type)}</>}
          </For>
        </span>
      )}
    </Show>
  );
}

type MentionPreview = {
  mention: DatabaseMention;
  originalValue: DatabaseCellValue;
};

/** A text cell's height, weight and ink in its layout. */
function textCellClassList(
  look: CellLook,
  cell: { editable: boolean; placeholder: boolean; string: boolean }
): Record<string, boolean> {
  return {
    'min-h-9': !look.property,
    'min-h-8 font-normal': look.property,
    'text-ink': look.ink,
    'text-ink-muted': !cell.editable && !look.ink,
    'text-ink-placeholder': cell.placeholder && !look.ink,
    'font-medium': cell.string && look.medium,
  };
}

/** A scalar or entity value that edits inline; entity values show their mention. */
function TextCell(props: {
  column: DatabaseViewColumn;
  value: DatabaseCellValue;
  rowCells?: Record<string, DatabaseCellValue>;
  emptyLabel?: string;
  wrap?: boolean;
  look: CellLook;
  editable: boolean;
  isEntity: boolean;
  mentionPreview: MentionPreview | undefined;
  hasResolvedMentionLabel: boolean;
  renderTextValue?: (value: string) => JSX.Element;
  renderLinkValue?: (url: string) => JSX.Element;
  renderMentionValue?: (id: string, type: DatabaseEntityType) => JSX.Element;
  ref: (element: HTMLButtonElement) => void;
  onNavigate?: (direction: 1 | -1) => boolean;
  onOpen?: (event?: MouseEvent | KeyboardEvent) => void;
  shiftOpens?: boolean;
  onBeginEdit: (seed?: string, event?: Event) => void;
  onClear: () => void;
}) {
  // Refreshes rebuild row objects; only a changed value may rerun renderers and remount previews.
  const value = createMemo(() => props.value);
  const entityIds = createMemo(() => multiEntityIds(props.column, value()));
  const formatted = () =>
    entityIds()?.join(', ') ??
    formatCellValue(props.column, value(), props.rowCells);
  const hasMentionLabel = () =>
    props.hasResolvedMentionLabel ||
    (!!entityIds()?.length &&
      !!props.column.specificEntityType &&
      !!props.renderMentionValue);
  const renderedValue = () => {
    const current = value();
    if (typeof current !== 'string') return formatted();
    if (props.column.dataType === 'STRING' && props.renderTextValue)
      return props.renderTextValue(current);
    if (props.column.dataType === 'LINK' && current && props.renderLinkValue)
      return props.renderLinkValue(current);
    return formatted();
  };
  const hint = () =>
    props.onOpen ? 'Click to open' : props.editable ? 'Click to edit' : '';
  return (
    <button
      ref={props.ref}
      type="button"
      data-cell-display
      data-cell-shift-open={props.shiftOpens ? '' : undefined}
      class="flex w-full min-w-0 items-center rounded px-2.5 py-1.5 text-left text-[13px] leading-5 outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-ink/50"
      classList={textCellClassList(props.look, {
        editable: props.editable,
        placeholder:
          (value() === null || entityIds()?.length === 0) &&
          !props.mentionPreview,
        string: props.column.dataType === 'STRING',
      })}
      aria-label={
        hasMentionLabel()
          ? undefined
          : `${props.column.name}: ${props.mentionPreview?.mention.label || formatted() || props.emptyLabel || 'Empty'}${hint() ? `. ${hint()}` : ''}`
      }
      aria-description={hasMentionLabel() && hint() ? hint() : undefined}
      aria-readonly={!props.editable}
      title={
        props.mentionPreview?.mention.label ||
        (!props.isEntity && !hasMentionLabel() && formatted()) ||
        undefined
      }
      onContextMenu={(event) => {
        // A link keeps the browser's own menu, with Copy link.
        if (isOnLink(event) || !props.onOpen || !props.editable) return;
        event.preventDefault();
        event.stopPropagation();
        props.onBeginEdit(undefined, event);
      }}
      onClick={(event) => {
        // A link in the value opens itself; the rest of the cell still edits.
        if (isOnLink(event)) return;
        if (props.onOpen) props.onOpen(event);
        else if (props.editable) props.onBeginEdit(undefined, event);
      }}
      onKeyDown={(event) => {
        // Enter on a focused link opens it, as a click does.
        if (event.key === 'Enter' && isOnLink(event)) return;
        if (
          props.onOpen &&
          event.key === 'Enter' &&
          !isComposingKey(event) &&
          !event.metaKey &&
          !event.ctrlKey &&
          !event.altKey
        ) {
          event.preventDefault();
          event.stopPropagation();
          props.onOpen(event);
          return;
        }
        if (!props.editable) return;
        if (isComposingKey(event)) {
          props.onBeginEdit('', event);
          return;
        }
        navigateOnTab(event, props.onNavigate);
        if (
          event.defaultPrevented ||
          event.metaKey ||
          event.ctrlKey ||
          event.altKey
        )
          return;
        if (isClearCellKey(event)) {
          event.preventDefault();
          event.stopPropagation();
          props.onClear();
        } else if (event.key === 'Enter' || event.key === 'F2') {
          event.preventDefault();
          event.stopPropagation();
          props.onBeginEdit(undefined, event);
        } else if (event.key.length === 1) {
          event.preventDefault();
          event.stopPropagation();
          props.onBeginEdit(event.key.length === 1 ? event.key : '', event);
        }
      }}
    >
      <Show when={hasMentionLabel()}>
        <span class="sr-only">{props.column.name}: </span>
      </Show>
      <span
        classList={{
          truncate: !props.wrap,
          'min-w-0 wrap-break-word': props.wrap,
        }}
      >
        <Switch
          fallback={
            renderedValue() || (
              <EmptyValue look={props.look}>
                {props.emptyLabel ?? '—'}
              </EmptyValue>
            )
          }
        >
          <Match when={props.mentionPreview}>
            {(preview) => preview().mention.label}
          </Match>
          <Match when={entityIds()?.length ? entityIds() : undefined}>
            {(ids) => (
              <MultiEntityValue
                ids={ids()}
                entityType={props.column.specificEntityType}
                renderMentionValue={props.renderMentionValue}
              />
            )}
          </Match>
          <Match
            when={
              props.isEntity &&
              typeof value() === 'string' &&
              props.renderMentionValue
                ? props.column.specificEntityType
                : undefined
            }
          >
            {(entityType) => (
              <>{props.renderMentionValue?.(String(value()), entityType())}</>
            )}
          </Match>
        </Switch>
      </span>
    </button>
  );
}

function InlineEditor(props: {
  renderTextEditor?: (props: DatabaseTextEditorProps) => JSX.Element;
  onInferMention?: (mention: DatabaseMention) => void;
  column: DatabaseViewColumn;
  originalValue: DatabaseCellValue;
  emptyLabel?: string;
  look: CellLook;
  draft: string;
  selectAll: boolean;
  mentionOpen?: boolean;
  onMentionClose?: () => void;
  onDraft: (value: string) => void;
  onWrite: (value: DatabaseCellValue) => Promise<boolean>;
  onClose: (restoreFocus?: boolean) => void;
  onEditorReady?: (focus: () => void) => void;
  onNavigate?: (direction: 1 | -1) => boolean;
  onNavigateRow?: (direction: 1 | -1) => boolean;
}) {
  let input: HTMLInputElement | undefined;
  let textFocus: (() => void) | undefined;
  const [error, setError] = createSignal('');
  const [focused, setFocused] = createSignal(false);
  const errorId = createUniqueId();
  let finishing = false;
  const parseNumber = (value: string) =>
    props.column.percentage
      ? inferDatabasePercentage(value)
      : props.column.currencyColumnId
        ? parseMonetaryInput(value)
        : inferDatabaseNumber(value);
  // An earlier row's save can settle this column's type while this editor is
  // focused. Keep its DOM for this edit; use the latest type when committing.
  const renderTextEditor =
    props.column.dataType === 'STRING' ? props.renderTextEditor : undefined;
  const initialDraft =
    props.originalValue === null
      ? ''
      : numberEditorDraft(props.column, props.originalValue);
  // The value's own height, weight and line height, so its lines wrap where
  // they did before the cell opened.
  const editorClass = () =>
    `${props.look.property ? 'min-h-8' : 'min-h-9'} w-full min-w-0 bg-transparent px-2.5 py-1.5 text-[13px] leading-5 text-ink outline-none`;
  const focus = () => {
    if (textFocus) {
      textFocus();
      return;
    }
    input?.focus({ preventScroll: true });
    if (props.selectAll) input?.select();
    else if (input?.type === 'text')
      input.setSelectionRange(input.value.length, input.value.length);
  };
  onMount(() => {
    focus();
  });
  function commit(restoreFocus = true) {
    if (finishing) return false;
    // References commit only through the native pick callback, never as raw @ text.
    if (props.column.dataType === 'ENTITY' || props.draft === initialDraft) {
      finishing = true;
      props.onClose(restoreFocus);
      return true;
    }
    const value =
      props.draft.trim() === ''
        ? null
        : props.column.dataType === 'NUMBER'
          ? parseNumber(props.draft)
          : props.draft;
    if (value === undefined) {
      setError('Enter a valid number');
      return false;
    }
    finishing = true;
    props.onClose(restoreFocus);
    fireAndForget(props.onWrite(value), 'database');
    return true;
  }
  const onKeyDown = (event: KeyboardEvent) => {
    event.stopPropagation();
    if (event.isComposing || event.keyCode === 229) return;
    if (props.mentionOpen) {
      if (['Enter', 'Tab', 'Escape'].includes(event.key))
        event.preventDefault();
      if (event.key === 'Escape') props.onMentionClose?.();
      return;
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      if (commit(!props.onNavigateRow))
        props.onNavigateRow?.(event.shiftKey ? -1 : 1);
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      finishing = true;
      props.onClose();
    }
    if (event.key === 'Tab') {
      commit(false);
      if (props.onNavigate?.(event.shiftKey ? -1 : 1)) event.preventDefault();
    }
    if (
      (event.key === 'ArrowDown' || event.key === 'ArrowUp') &&
      !event.shiftKey &&
      !event.altKey &&
      props.onNavigateRow
    ) {
      const direction = event.key === 'ArrowDown' ? 1 : -1;
      if (!caretOnEdgeLine(event.currentTarget, direction)) return;
      event.preventDefault();
      commit(false);
      props.onNavigateRow(direction);
    }
  };
  return (
    <Tooltip
      open={Boolean(error()) && focused()}
      triggerOnFocusOnly
      placement="bottom-start"
      gutter={4}
      overflowPadding={16}
      fitViewport
    >
      <Tooltip.Trigger as="div" tabindex={-1} class="relative min-w-0">
        <Show
          when={renderTextEditor}
          fallback={
            <input
              data-input-surface="grid-cell"
              ref={(element) => {
                input = element;
                props.onEditorReady?.(focus);
              }}
              type="text"
              data-cell-text-editor
              placeholder={props.emptyLabel}
              inputmode={
                props.column.dataType === 'NUMBER' ? 'decimal' : undefined
              }
              aria-label={`Edit ${props.column.name}`}
              aria-invalid={Boolean(error())}
              aria-errormessage={error() ? errorId : undefined}
              value={props.draft}
              onInput={(event) => {
                props.onDraft(event.currentTarget.value);
                if (
                  event.currentTarget.value.trim() === '' ||
                  parseNumber(event.currentTarget.value) !== undefined
                )
                  setError('');
              }}
              onFocus={() => setFocused(true)}
              onBlur={() => {
                setFocused(false);
                if (!props.mentionOpen) commit(false);
              }}
              onKeyDown={onKeyDown}
              class={editorClass()}
              classList={{
                'font-medium':
                  props.column.dataType === 'STRING' && props.look.medium,
              }}
            />
          }
        >
          {(render) =>
            render()({
              label: `Edit ${props.column.name}`,
              get value() {
                return props.draft;
              },
              get class() {
                // Only a text column opens this editor, so a grid keeps its text
                // weight even if the column's type changes while it is open.
                return `${editorClass()}${props.look.medium ? ' font-medium' : ''}`;
              },
              autoFocus: true,
              selectAll: props.selectAll,
              // Enter saves and moves down; Shift+Enter would move up, and the
              // next line typed would land in the record above.
              lineBreakOnShiftEnter: true,
              inferType: props.column.inferType,
              onInferMention: (mention) => {
                // Removing a focused editor can synchronously blur it. The typed
                // reference write owns this commit; do not also save the @ draft.
                finishing = true;
                props.onInferMention?.(mention);
              },
              onInput: props.onDraft,
              onKeyDown,
              onBlur: () => {
                if (!props.mentionOpen) commit(false);
              },
              onReady: (focus) => {
                textFocus = focus;
                props.onEditorReady?.(focus);
              },
            })
          }
        </Show>
        {/* The text editor has no placeholder of its own: while it holds no
            text (blank text saves as no value), it keeps the cell's label,
            as the input's placeholder does. */}
        <Show
          when={
            renderTextEditor && props.emptyLabel && props.draft.trim() === ''
          }
        >
          <span
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 flex items-center px-2.5 py-1.5 text-[13px] leading-5"
          >
            <span class="min-w-0">
              <EmptyValue look={props.look}>{props.emptyLabel}</EmptyValue>
            </span>
          </span>
        </Show>
        <Show when={error() && !focused()}>
          <span id={errorId} class="sr-only">
            {error()}
          </span>
        </Show>
      </Tooltip.Trigger>
      <Show when={error() && focused()}>
        <Tooltip.Portal>
          <Tooltip.Content class="pointer-events-none z-tool-tip w-max max-w-[min(24rem,calc(100vw-32px))] rounded-lg border border-edge bg-tooltip px-2 py-1 text-xs text-failure-ink shadow-md wrap-break-word">
            <span id={errorId} role="alert">
              {error()}
            </span>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Show>
    </Tooltip>
  );
}

/** One pending measurement per mounted editor, with no per-cell observers. */
function createEditorMeasurement(columnType: () => string) {
  let pending: UiOperation | undefined;
  onCleanup(() => pending?.cancel());
  return {
    measure(work: () => void, event?: Event, cold = false) {
      pending?.cancel();
      const operation = startUiOperation('database.cell.editor.open', {
        event,
        attributes: {
          'database.column_type': columnType(),
          'ui.cold_mount': cold,
        },
      });
      pending = operation;
      try {
        operation.run(work);
        operation.afterPaint();
      } catch (error) {
        operation.finish('error');
        throw error;
      }
    },
  };
}

function SelectCell(props: GridCellProps) {
  const look = cellLook(props);
  const opening = createEditorMeasurement(() => props.column.dataType);
  let openingEvent: Event | undefined;
  const [open, setOpen] = createSignal(false);
  const [search, setSearch] = createSignal('');
  const [error, setError] = createSignal('');
  const editing = useOptionEditing();
  let searchInput: HTMLInputElement | undefined;
  const selected = createMemo(() =>
    databaseCellValues(props.value, props.column)
      .filter((value) => value !== null)
      .map(String)
  );
  const label = () => selected().join(', ');
  const withOption = (option: string, checked = true) => {
    if (!props.column.isMultiSelect) return option;
    const values = selected().filter((value) => value !== option);
    if (checked) values.push(option);
    return values.length
      ? JSON.stringify(
          props.column.dataType === 'SELECT_NUMBER'
            ? values.map(Number)
            : values
        )
      : null;
  };
  // The picker mounts on first use; until then the cell is a plain button.
  const [mounted, setMounted] = createSignal(false);
  const edit = (seed?: string, event?: Event) => {
    openingEvent = undefined;
    opening.measure(
      () => {
        setSearch(seed ?? '');
        setError('');
        setMounted(true);
        setOpen(true);
      },
      event,
      !mounted()
    );
  };
  const keys = createPopupCellKeys({
    get onNavigate() {
      return props.onNavigate;
    },
    edit: (event) => edit(undefined, event),
    close: () => setOpen(false),
  });
  onMount(() =>
    props.onReady?.({ focus: keys.focus, edit: (seed) => edit(seed) })
  );
  onCleanup(() => props.onReady?.(undefined));
  function tabAway(event: KeyboardEvent, chosen: string | undefined) {
    if (event.key !== 'Tab' || !props.onNavigate) return;
    event.preventDefault();
    event.stopPropagation();
    if (chosen !== undefined && chosen !== label())
      fireAndForget(props.onWrite(withOption(chosen)), 'database');
    keys.leave(event.shiftKey ? -1 : 1);
  }
  function pick(option: string) {
    if (props.column.isMultiSelect)
      fireAndForget(
        props.onWrite(withOption(option, !selected().includes(option))),
        'database'
      );
    else {
      fireAndForget(props.onWrite(option), 'database');
      setOpen(false);
    }
  }
  async function create(value: string) {
    setError('');
    const saved = props.column.isMultiSelect
      ? await props.onAddOption(value, withOption(value))
      : await props.onAddOption(value);
    if (!saved) setError('Could not save. Try again.');
    else if (props.column.isMultiSelect) {
      setSearch('');
      searchInput?.focus();
    } else setOpen(false);
  }
  const trigger = {
    'data-cell-display': '',
    onPointerDown: (event: PointerEvent) => {
      openingEvent = event;
    },
    ref: keys.triggerRef,
    get class() {
      return `group flex h-auto w-full min-w-0 items-center justify-between rounded px-2.5 py-1 text-left outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-ink/50 ${look.property ? 'min-h-8 font-normal' : 'min-h-9'} ${look.ink ? 'text-ink' : ''}`;
    },
    get 'aria-label'() {
      return `${props.column.name}: ${label() || 'Empty'}`;
    },
    'aria-haspopup': 'listbox' as const,
    onKeyDown: (event: KeyboardEvent) => {
      if (isComposingKey(event)) {
        edit('');
        return;
      }
      if (keys.tabFromTrigger(event)) return;
      if (isClearCellKey(event)) {
        event.preventDefault();
        event.stopPropagation();
        if (props.column.nullable !== false)
          fireAndForget(props.onWrite(null), 'database');
        return;
      }
      if (
        event.key.length === 1 &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey &&
        event.key !== ' '
      ) {
        event.preventDefault();
        edit(event.key, event);
      }
    },
  };
  const shown = () => (
    <>
      <Show
        when={label()}
        fallback={
          <EmptyValue
            look={look}
            class={`text-ink-placeholder ${props.emptyLabel ? 'text-[13px] leading-5' : 'text-xs'}`}
          >
            {props.emptyLabel || '—'}
          </EmptyValue>
        }
      >
        <span class="flex min-w-0 flex-wrap gap-1">
          <For each={selected()}>
            {(value) => (
              <SelectPill label={value} column={props.column} ink={look.ink} />
            )}
          </For>
        </span>
      </Show>
      <CaretDownIcon class="ml-1 size-3 shrink-0 text-ink-muted opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100" />
    </>
  );
  return (
    <Show
      when={mounted()}
      fallback={
        <button
          type="button"
          {...trigger}
          aria-expanded="false"
          onClick={(event) => edit(undefined, event)}
        >
          {shown()}
        </button>
      }
    >
      <Popover
        open={open()}
        onOpenChange={(value) => {
          // A pick closes the picker without passing here; opening starts afresh.
          if (value) {
            edit(undefined, openingEvent);
            openingEvent = undefined;
          } else {
            setOpen(false);
          }
        }}
        placement="bottom-start"
        gutter={4}
      >
        <Popover.Trigger {...trigger}>{shown()}</Popover.Trigger>
        <Popover.Portal mount={props.popupMount}>
          <Popover.Content
            class="menu-surface z-action-menu min-w-[var(--kb-popper-anchor-width)] max-w-[min(32rem,calc(100vw-16px))] p-1.5 outline-none"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              searchInput?.focus();
            }}
            onCloseAutoFocus={keys.onCloseAutoFocus}
          >
            <OptionPicker
              column={props.column}
              selected={selected()}
              search={search()}
              onSearch={(value) => {
                setSearch(value);
                setError('');
              }}
              onPick={pick}
              onClear={() => {
                fireAndForget(props.onWrite(null), 'database');
                setOpen(false);
              }}
              onCreate={(value) => fireAndForget(create(value), 'database')}
              onKeyDown={tabAway}
              editing={editing}
              inputRef={(element) => {
                searchInput = element;
              }}
              error={error()}
            />
          </Popover.Content>
        </Popover.Portal>
      </Popover>
    </Show>
  );
}

/** Date and date-range cells edit through the shared property selectors. */
function DateCell(props: GridCellProps) {
  const look = cellLook(props);
  const opening = createEditorMeasurement(() => props.column.dataType);
  let openingEvent: Event | undefined;
  const [open, setOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const label = () =>
    formatCellValue(props.column, props.value, props.rowCells);
  // The selector mounts on first use; until then the cell is a plain button.
  const [mounted, setMounted] = createSignal(false);
  const edit = (seed?: string, event?: Event) => {
    openingEvent = undefined;
    opening.measure(
      () => {
        setQuery(seed ?? '');
        setMounted(true);
        setOpen(true);
      },
      event,
      !mounted()
    );
  };
  const keys = createPopupCellKeys({
    get onNavigate() {
      return props.onNavigate;
    },
    edit: (event) => edit(undefined, event),
    close: () => setOpen(false),
  });
  onMount(() =>
    props.onReady?.({ focus: keys.focus, edit: (seed) => edit(seed) })
  );
  onCleanup(() => props.onReady?.(undefined));
  const trigger = {
    'data-cell-display': '',
    onPointerDown: (event: PointerEvent) => {
      openingEvent = event;
    },
    ref: keys.triggerRef,
    // A ghost button's look, on a plain button the cell can afford a thousand of.
    get class() {
      return `relative inline-flex h-auto w-full min-w-0 items-center justify-start rounded px-2.5 py-1.5 text-left text-[13px] leading-5 font-normal whitespace-nowrap outline-none hover:bg-hover hover:text-ink focus-visible:ring-2 focus-visible:ring-ink/50 ${look.property ? 'min-h-8' : 'min-h-9 border border-transparent'} ${look.ink ? 'text-ink' : 'text-ink-muted'}`;
    },
    get 'aria-label'() {
      return `${props.column.name}: ${label() || props.emptyLabel || 'Empty'}. Click to edit`;
    },
    onKeyDown: (event: KeyboardEvent) => {
      if (isComposingKey(event) || keys.tabFromTrigger(event)) return;
      if (isClearCellKey(event)) {
        event.preventDefault();
        event.stopPropagation();
        fireAndForget(props.onWrite(null), 'database');
      } else if (
        event.key.length === 1 &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey
      ) {
        event.preventDefault();
        event.stopPropagation();
        edit(event.key, event);
      }
    },
  };
  const shown = () => (
    <span class="truncate">
      {label() || (
        <EmptyValue look={look} class="text-ink-placeholder">
          {props.emptyLabel || '—'}
        </EmptyValue>
      )}
    </span>
  );
  return (
    <Show
      when={mounted()}
      fallback={
        <button
          type="button"
          {...trigger}
          aria-haspopup="true"
          aria-expanded="false"
          onClick={(event) => edit(undefined, event)}
        >
          {shown()}
        </button>
      }
    >
      <Dropdown
        open={open()}
        onOpenChange={(value) => {
          if (value) {
            edit(undefined, openingEvent);
            openingEvent = undefined;
          } else setOpen(false);
        }}
      >
        <Dropdown.Trigger as="button" {...trigger}>
          {shown()}
        </Dropdown.Trigger>
        <Dropdown.Content
          class={
            props.column.dataType === 'DATE_RANGE'
              ? // The range fields open their date and time lists inside.
                'portal-scope w-max max-w-[calc(100vw-1rem)] overflow-visible p-0 text-sm'
              : 'flex max-h-96 w-70 flex-col overflow-hidden p-0 text-sm'
          }
          // A menu's closing animation must not delay Tab into the next cell.
          style={{ animation: 'none' }}
          onKeyDown={(event: KeyboardEvent) => {
            if (event.key !== 'Tab' || event.isComposing) return;
            event.preventDefault();
            keys.leave(event.shiftKey ? -1 : 1);
          }}
          onCloseAutoFocus={keys.onCloseAutoFocus}
        >
          <Show
            when={props.column.dataType === 'DATE_RANGE'}
            fallback={
              <PropertyDateSelector
                property={{ displayName: props.column.name }}
                selectedDate={fromCellDate(props.value)}
                initialQuery={query()}
                onSelectDate={(date) =>
                  fireAndForget(
                    props.onWrite(date ? toCellDate(date) : null),
                    'database'
                  )
                }
                onClose={() => setOpen(false)}
              />
            }
          >
            <TimeRangeEditor
              subject={props.column.name}
              range={cellTimeRange(props.value)}
              onChange={(range) =>
                fireAndForget(
                  props.onWrite(range ? toCellTimeRange(range) : null),
                  'database'
                )
              }
              onClear={() => setOpen(false)}
            />
          </Show>
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}

function numberEditorDraft(
  column: DatabaseViewColumn,
  value: DatabaseCellValue
): string {
  return column.percentage && typeof value === 'number'
    ? percentagePointsText(value)
    : String(value);
}

/**
 * Multi-line text keeps its arrows until the caret is on the first or last
 * line, whether lines end at a newline or wrap.
 */
function caretOnEdgeLine(
  target: EventTarget | null,
  direction: 1 | -1
): boolean {
  if (target instanceof HTMLInputElement) return true;
  if (!(target instanceof HTMLElement)) return false;
  const selection = target.ownerDocument.getSelection();
  if (!selection?.rangeCount || !selection.isCollapsed) return false;
  const caret = selection.getRangeAt(0);
  const before = target.ownerDocument.createRange();
  before.selectNodeContents(target);
  before.setEnd(caret.startContainer, caret.startOffset);
  const after = target.ownerDocument.createRange();
  after.selectNodeContents(target);
  after.setStart(caret.endContainer, caret.endOffset);
  const rest = direction === 1 ? after : before;
  if (rest.toString().includes('\n')) return false;
  const behind = visibleBoxes(before);
  const ahead = visibleBoxes(after);
  // The caret's own box can't place it: where a line wraps, the end of one
  // line and the start of the next are the same position, and beside a pill
  // the caret has no box. Read its line from the text beside it, on the side
  // that keeps the arrow in the cell when the position is ambiguous. At
  // worst the arrow first moves the caret to the start or end of its line.
  let line: DOMRect | undefined;
  if (direction === 1) {
    const startsLine = !behind.length || before.toString().endsWith('\n');
    line = startsLine ? ahead[0] : behind.at(-1);
  } else {
    const endsLine = !ahead.length || after.toString().startsWith('\n');
    line = endsLine ? behind.at(-1) : ahead[0];
  }
  // Nothing beside the caret: an empty editor, or an empty last line.
  if (!line) return true;
  const middle = line.top + line.height / 2;
  return (direction === 1 ? ahead : behind).every((box) =>
    direction === 1 ? box.top <= middle : box.bottom >= middle
  );
}

/** A range's boxes that draw something; empty ones mark the caret's own spot. */
function visibleBoxes(range: Range) {
  return Array.from(range.getClientRects()).filter((box) => box.width > 0);
}
