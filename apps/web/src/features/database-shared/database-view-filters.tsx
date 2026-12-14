import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import XIcon from '@icon/system/regular/x.svg';
import { TagDot } from '@property/tags/TagDot';
import { Input, type InputProps } from '@ui';
import { Button } from '@ui/components/Button';
import { Dropdown } from '@ui/components/Dropdown';
import {
  createMemo,
  createSignal,
  For,
  Index,
  Match,
  Show,
  Switch,
} from 'solid-js';
import type {
  Conjunction,
  FilterGroup,
  FilterNode,
  FilterTest,
} from '../../lib/core/database-sql/generated/types';
import { percentagePointsText } from '../database/core/column-inference';
import type { DatabaseViewColumn } from '../database/core/database-view';
import {
  addColumnCondition,
  addCondition,
  addGroup,
  completeFilter,
  defaultCondition,
  type FilterPath,
  filterOperators,
  filtersColumn,
  isComplete,
  operatorChoiceOf,
  removeNode,
  setConjunction,
  unwrapLoneGroup,
  updateCondition,
  withOperator,
} from '../database/core/view-query';
import { ViewSelect } from './view-select';

const CONJUNCTIONS: { value: Conjunction; label: string }[] = [
  { value: 'and', label: 'And' },
  { value: 'or', label: 'Or' },
];

const GROUP_MATCHES: { value: Conjunction; label: string }[] = [
  { value: 'and', label: 'All of' },
  { value: 'or', label: 'Any of' },
];

function groupMatchLabel(conjunction: Conjunction) {
  return GROUP_MATCHES.find((match) => match.value === conjunction)?.label;
}

const EMPTY: FilterGroup = { conjunction: 'and', conditions: [] };

/**
 * A panel's unsaved filter. It saves only a change to the records it keeps,
 * and a removal that takes the focused button with it hands focus to the
 * panel's Add condition.
 */
function createFilterDraft(
  initial: FilterGroup,
  props: {
    filter: FilterGroup | null | undefined;
    onChange: (filter: FilterGroup | null) => void;
  }
) {
  const [draft, setDraft] = createSignal(initial);
  let addConditionButton: HTMLButtonElement | undefined;
  const change = (next: FilterGroup) => {
    setDraft(next);
    const saved = completeFilter(next);
    const before = props.filter ?? null;
    if (
      JSON.stringify(saved && unwrapLoneGroup(saved)) !==
      JSON.stringify(before && unwrapLoneGroup(before))
    )
      props.onChange(saved);
  };
  return {
    draft,
    change,
    remove: (next: FilterGroup) => {
      change(next);
      if (document.activeElement === document.body) addConditionButton?.focus();
    },
    addConditionRef: (button: HTMLButtonElement) => {
      addConditionButton = button;
    },
  };
}

/** How many conditions a filter tests, nested ones included. */
export function filterConditionCount(filter: FilterGroup | null | undefined) {
  return (filter?.conditions ?? []).reduce(
    (count, node): number =>
      count + (node.kind === 'condition' ? 1 : filterConditionCount(node)),
    0
  );
}

/**
 * Edits a view's filter. Conditions still being filled in stay here and are
 * left out of what the view saves; every finished change saves at once.
 */
export function FilterPanel(props: {
  columns: DatabaseViewColumn[];
  filter: FilterGroup | null | undefined;
  onChange: (filter: FilterGroup | null) => void;
}) {
  const { draft, change, remove, addConditionRef } = createFilterDraft(
    props.filter ?? EMPTY,
    props
  );
  const groupMatch = () =>
    draft().conjunction === 'and' ? 'Add “any of” group' : 'Add “all of” group';
  return (
    <div class="w-136 max-w-full text-sm">
      <div class="flex max-h-80 flex-col gap-2 overflow-auto">
        <Index each={draft().conditions}>
          {(node, index) => (
            <div class="flex items-start gap-1.5 mobile:flex-col mobile:items-stretch mobile:gap-1">
              <Switch
                fallback={
                  <span class="flex h-8 w-20 shrink-0 items-center px-2 text-ink-muted mobile:h-6 mobile:w-auto mobile:px-0">
                    {draft().conjunction === 'and' ? 'And' : 'Or'}
                  </span>
                }
              >
                <Match when={index === 0}>
                  <span class="flex h-8 w-20 shrink-0 items-center px-2 text-ink-muted mobile:h-6 mobile:w-auto mobile:px-0">
                    Where
                  </span>
                </Match>
                <Match when={index === 1}>
                  <ViewSelect
                    label="Match conditions with"
                    value={draft().conjunction}
                    class="w-20 shrink-0"
                    options={CONJUNCTIONS}
                    onChange={(conjunction) =>
                      change(setConjunction(draft(), [], conjunction))
                    }
                  />
                </Match>
              </Switch>
              <NodeEditor
                columns={props.columns}
                node={node()}
                path={[index]}
                root={draft()}
                onChange={change}
                onRemove={(path) => remove(removeNode(draft(), path))}
              />
            </div>
          )}
        </Index>
      </div>
      <div class="mt-3 flex flex-wrap items-center justify-between gap-y-1">
        <div class="flex flex-wrap items-center gap-1">
          <Button
            ref={addConditionRef}
            variant="ghost"
            size="sm"
            disabled={!props.columns.length}
            onClick={() => change(addCondition(draft(), [], props.columns[0]))}
          >
            <PlusIcon class="size-3.5" /> Add condition
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={!props.columns.length}
            onClick={() => change(addGroup(draft(), [], props.columns[0]))}
          >
            <PlusIcon class="size-3.5" /> {groupMatch()}
          </Button>
        </div>
        <Show when={draft().conditions.length}>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => remove({ ...draft(), conditions: [] })}
          >
            Clear filters
          </Button>
        </Show>
      </div>
    </div>
  );
}

/** One column's conditions, edited from its header; the rest of the filter stays as it is. */
export function ColumnFilterPanel(props: {
  column: DatabaseViewColumn;
  columns: DatabaseViewColumn[];
  filter: FilterGroup | null | undefined;
  onChange: (filter: FilterGroup | null) => void;
}) {
  const start = props.filter ?? EMPTY;
  // A first row that needs no value would filter as soon as it showed, so the
  // panel opens without one, and Add condition applies it.
  const seed =
    filtersColumn(start, props.column.id) ||
    isComplete(defaultCondition(props.column).test)
      ? start
      : addColumnCondition(start, props.column);
  const { draft, change, remove, addConditionRef } = createFilterDraft(
    seed,
    props
  );
  const removeRows = (next: FilterGroup) => remove(unwrapLoneGroup(next));
  const rows = () =>
    draft()
      .conditions.map((node, index) => ({ node, index }))
      .filter(
        ({ node }) =>
          node.kind === 'condition' && node.column === props.column.id
      );
  return (
    <div class="flex w-84 max-w-full flex-col gap-2 text-sm">
      <Index each={rows()}>
        {(row, position) => (
          <Show when={conditionOf(row().node)}>
            {(condition) => (
              <>
                <Show when={position > 0}>
                  <span class="px-2 text-ink-muted">
                    {draft().conjunction === 'and' ? 'And' : 'Or'}
                  </span>
                </Show>
                <ConditionEditor
                  columns={props.columns}
                  condition={condition()}
                  fixedColumn
                  onChange={(next) =>
                    change(updateCondition(draft(), [row().index], () => next))
                  }
                  onRemove={() =>
                    removeRows(removeNode(draft(), [row().index]))
                  }
                />
              </>
            )}
          </Show>
        )}
      </Index>
      <div class="flex items-center justify-between">
        <Button
          ref={addConditionRef}
          variant="ghost"
          size="sm"
          onClick={() => change(addColumnCondition(draft(), props.column))}
        >
          <PlusIcon class="size-3.5" /> Add condition
        </Button>
        <Show when={rows().length}>
          <Button
            variant="ghost"
            size="sm"
            onClick={() =>
              removeRows({
                ...draft(),
                conditions: draft().conditions.filter(
                  (node) =>
                    node.kind !== 'condition' || node.column !== props.column.id
                ),
              })
            }
          >
            Clear
          </Button>
        </Show>
      </div>
    </div>
  );
}

/** A condition, or a nested group headed by how its conditions combine. */
function NodeEditor(props: {
  columns: DatabaseViewColumn[];
  node: FilterNode;
  path: FilterPath;
  root: FilterGroup;
  onChange: (root: FilterGroup) => void;
  onRemove: (path: FilterPath) => void;
}) {
  return (
    <Switch>
      <Match when={conditionOf(props.node)}>
        {(condition) => (
          <ConditionEditor
            columns={props.columns}
            condition={condition()}
            onChange={(next) =>
              props.onChange(
                updateCondition(props.root, props.path, () => next)
              )
            }
            onRemove={() => props.onRemove(props.path)}
          />
        )}
      </Match>
      <Match when={groupOf(props.node)}>
        {(group) => (
          <div
            role="group"
            aria-label={`Filter group: ${groupMatchLabel(group().conjunction)}`}
            class="flex min-w-0 flex-1 flex-col gap-2 rounded-md border border-edge-muted p-2 mobile:flex-none"
          >
            <div class="flex items-center gap-1.5">
              <ViewSelect
                label="Match conditions in group"
                value={group().conjunction}
                class="w-24 shrink-0"
                options={GROUP_MATCHES}
                onChange={(conjunction) =>
                  props.onChange(
                    setConjunction(props.root, props.path, conjunction)
                  )
                }
              />
              <Button
                aria-label="Remove group"
                tooltip="Remove group"
                variant="ghost"
                size="icon-md"
                class="ms-auto"
                onClick={() => props.onRemove(props.path)}
              >
                <TrashIcon class="size-4 touch:size-3.5" />
              </Button>
            </div>
            <Index each={group().conditions}>
              {(node, index) => (
                <NodeEditor
                  columns={props.columns}
                  node={node()}
                  path={[...props.path, index]}
                  root={props.root}
                  onChange={props.onChange}
                  onRemove={props.onRemove}
                />
              )}
            </Index>
            <div>
              <Button
                variant="ghost"
                size="sm"
                onClick={() =>
                  props.onChange(
                    addCondition(props.root, props.path, props.columns[0])
                  )
                }
              >
                <PlusIcon class="size-3.5" /> Add condition
              </Button>
            </div>
          </div>
        )}
      </Match>
    </Switch>
  );
}

type Condition = Extract<FilterNode, { kind: 'condition' }>;
type Group = Extract<FilterNode, { kind: 'group' }>;

function conditionOf(node: FilterNode): Condition | undefined {
  return node.kind === 'condition' ? node : undefined;
}

function groupOf(node: FilterNode): Group | undefined {
  return node.kind === 'group' ? node : undefined;
}

function ConditionEditor(props: {
  columns: DatabaseViewColumn[];
  condition: Condition;
  /** Edited from the column's own header, so the column isn't chosen here. */
  fixedColumn?: boolean;
  onChange: (condition: Condition) => void;
  onRemove: () => void;
}) {
  const column = () =>
    props.columns.find((item) => item.id === props.condition.column);
  const setTest = (test: FilterTest) =>
    props.onChange({ ...props.condition, test });
  return (
    <div class="flex min-w-0 flex-1 items-start gap-1.5 mobile:flex-none">
      <div class="flex min-w-0 flex-1 flex-wrap items-center gap-1.5 mobile:flex-col mobile:flex-nowrap mobile:items-stretch">
        <Show when={!props.fixedColumn}>
          <ViewSelect
            label="Filter property"
            value={props.condition.column}
            class="w-28 min-w-0 mobile:w-full"
            truncatedTooltip
            options={props.columns.map((item) => ({
              value: item.id,
              label: item.name,
            }))}
            onChange={(value) => {
              const next = props.columns.find((item) => item.id === value);
              if (next) props.onChange(defaultCondition(next));
            }}
          />
        </Show>
        <Show when={column()}>
          {(current) => (
            <>
              <ViewSelect
                label="Filter condition"
                value={operatorChoiceOf(current(), props.condition.test)?.id}
                class="w-36 min-w-0 mobile:w-full"
                truncatedTooltip
                options={filterOperators(current()).map((choice) => ({
                  value: choice.id,
                  label: choice.label,
                }))}
                onChange={(value) => {
                  const choice = filterOperators(current()).find(
                    (option) => option.id === value
                  );
                  if (choice)
                    setTest(
                      withOperator(props.condition.test, choice.operator)
                    );
                }}
              />
              <TestValue
                column={current()}
                test={props.condition.test}
                onChange={setTest}
              />
            </>
          )}
        </Show>
      </div>
      <Button
        aria-label="Remove filter"
        tooltip="Remove filter"
        variant="ghost"
        size="icon-md"
        onClick={props.onRemove}
      >
        <XIcon class="size-4 touch:size-3.5" />
      </Button>
    </div>
  );
}

function FilterValueInput(props: InputProps) {
  return (
    <Input
      aria-label="Filter value"
      size="row"
      class="min-w-28 flex-1 mobile:flex-none"
      {...props}
    />
  );
}

/** What a test compares against: text, a number, a day, or options. */
function TestValue(props: {
  column: DatabaseViewColumn;
  test: FilterTest;
  onChange: (test: FilterTest) => void;
}) {
  const text = () => (props.test.kind === 'text' ? props.test : undefined);
  const number = () => (props.test.kind === 'number' ? props.test : undefined);
  const date = () =>
    props.test.kind === 'date' || props.test.kind === 'dateRange'
      ? props.test
      : undefined;
  const options = () =>
    props.test.kind === 'options' ? props.test : undefined;
  return (
    <Switch>
      <Match when={text()}>
        {(test) => (
          <FilterValueInput
            value={test().value}
            placeholder="Enter a value…"
            onInput={(event) =>
              props.onChange({ ...test(), value: event.currentTarget.value })
            }
          />
        )}
      </Match>
      <Match when={number()}>
        {(test) => (
          <FilterValueInput
            type="number"
            value={
              Number.isFinite(test().value)
                ? props.column.percentage
                  ? percentagePointsText(test().value)
                  : test().value
                : ''
            }
            placeholder={
              props.column.percentage ? 'Enter a percent…' : 'Enter a number…'
            }
            onInput={(event) =>
              props.onChange({
                ...test(),
                value:
                  event.currentTarget.value === ''
                    ? Number.NaN
                    : props.column.percentage
                      ? Number(event.currentTarget.value) / 100
                      : Number(event.currentTarget.value),
              })
            }
          />
        )}
      </Match>
      <Match when={date()}>
        {(test) => (
          <FilterValueInput
            type="date"
            value={test().value.slice(0, 10)}
            onInput={(event) =>
              props.onChange({
                ...test(),
                value: event.currentTarget.value
                  ? `${event.currentTarget.value}T00:00:00Z`
                  : '',
              })
            }
          />
        )}
      </Match>
      <Match when={options()}>
        {(test) => (
          <OptionsValue
            column={props.column}
            test={test()}
            onChange={props.onChange}
          />
        )}
      </Match>
    </Switch>
  );
}

type OptionsTest = Extract<FilterTest, { kind: 'options' }>;

/** Options picked like every filter menu: checkboxes, colour dots and Only. */
function OptionsValue(props: {
  column: DatabaseViewColumn;
  test: OptionsTest;
  onChange: (test: FilterTest) => void;
}) {
  const chosen = createMemo(() =>
    props.column.options.filter((option) =>
      props.test.options.includes(option.id)
    )
  );
  const setChecked = (id: string, checked: boolean) => {
    if (checked === props.test.options.includes(id)) return;
    props.onChange({
      ...props.test,
      options: checked
        ? [...props.test.options, id]
        : props.test.options.filter((option) => option !== id),
    });
  };
  return (
    <Dropdown>
      <Dropdown.Trigger
        variant="ghost"
        aria-label="Filter value"
        class="h-8 min-w-28 flex-1 justify-start gap-1.5 rounded-md border border-edge-muted bg-input px-2 text-sm touch:min-w-28 mobile:flex-none"
      >
        <Show
          when={chosen().length}
          fallback={<span class="text-ink-placeholder">Choose</span>}
        >
          <span class="flex shrink-0 items-center gap-0.5">
            <For each={chosen()}>
              {(option) => (
                <Show when={option.color}>
                  {(color) => <TagDot color={color()} class="size-2" />}
                </Show>
              )}
            </For>
          </span>
          <span class="min-w-0 truncate">
            {chosen()
              .map((option) => option.label)
              .join(', ')}
          </span>
        </Show>
      </Dropdown.Trigger>
      <Dropdown.Content class="max-h-64 min-w-44 overflow-auto">
        <Index each={props.column.options}>
          {(option) => (
            <Dropdown.MultiSelectItem
              checked={props.test.options.includes(option().id)}
              label={option().label}
              onChange={(checked) => setChecked(option().id, checked)}
              onOnly={() =>
                props.onChange({ ...props.test, options: [option().id] })
              }
            >
              <Show when={option().color}>
                {(color) => <TagDot color={color()} class="size-2" />}
              </Show>
              <span class="flex-1 truncate">{option().label}</span>
            </Dropdown.MultiSelectItem>
          )}
        </Index>
      </Dropdown.Content>
    </Dropdown>
  );
}
