import { globalSplitManager } from '@app/signal/splitLayout';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import { EntityDisplayName } from '@property/component/EntityDisplayName';
import type { TaskDependencyLoad } from '@property/context/task-dependency-load';
import { propertyPillClasses } from '@property/extractors/property-pill-classes';
import { usePropertyEntityDisplay } from '@property/hooks/usePropertyEntityDisplay';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { TaskDependencyErrorPill } from '@property/views/task-dependency-error-pill';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import { createCallback } from '@solid-primitives/rootless';
import { cn, Dropdown, Tooltip } from '@ui';
import deepEqual from 'fast-deep-equal';
import { createMemo, For, mapArray, Show } from 'solid-js';
import type { EntityData } from '../types/entity';
import { getTaskStatus } from '../utils/task-properties';
import { soupPropertyToProperty } from './property-helpers';
import { useTaskReferenceLookup } from './task-reference-lookup';

/** Stored reference values, rendered with the shared property preview cache. */
export function EntityReferenceProperties(props: {
  entity: EntityData;
  propertyIds: readonly string[];
  compact: boolean;
  dependencyLoad?: TaskDependencyLoad;
}) {
  const failedDefinitions = (): string[] => {
    if (
      !props.dependencyLoad?.error() ||
      !props.dependencyLoad.appliesTo(props.entity.id)
    )
      return [];
    return [
      SYSTEM_PROPERTY_IDS.DEPENDS_ON,
      SYSTEM_PROPERTY_IDS.BLOCKING,
    ].filter((id) => props.propertyIds.includes(id));
  };
  // Each reference keeps one object for as long as it is shown: this runs again
  // when the layout changes which columns draw (`propertyIds`) and whenever the
  // entity updates, and `mapArray` below keys by object, so fresh objects would
  // rebuild every pill and start its read again (a flash).
  let known = new Map<string, { reference: EntityReference; label: string }>();
  const references = createMemo(() => {
    const properties =
      'properties' in props.entity ? props.entity.properties : [];
    const next = new Map<
      string,
      { reference: EntityReference; label: string }
    >();
    const list = (properties ?? []).flatMap((property) => {
      if (
        !props.propertyIds.includes(property.definition.id) ||
        failedDefinitions().includes(property.definition.id)
      )
        return [];
      const value = soupPropertyToProperty(property);
      if (value.valueType !== 'ENTITY') return [];
      return (value.value ?? []).map((reference) => {
        const key = `${property.definition.id}:${reference.entity_type}:${reference.entity_id}`;
        const previous = known.get(key);
        const item =
          previous && previous.label === value.displayName
            ? previous
            : { reference, label: value.displayName };
        next.set(key, item);
        return item;
      });
    });
    known = next;
    return list;
  });

  const lookup = useTaskReferenceLookup();
  const displays = mapArray(references, (value) => {
    const display = usePropertyEntityDisplay(
      () => value.reference.entity_id,
      () => value.reference.entity_type
    );
    // A pill stays mounted while its read reloads: the preview is briefly
    // unreadable whenever it refreshes or a row is rebuilt, and that is not
    // a loss of access. A task the list has loaded is known to be visible.
    const visible = createMemo<boolean>((previous) => {
      if (
        value.reference.entity_type === 'TASK' &&
        lookup?.(value.reference.entity_id)
      )
        return true;
      return display.isLoading() ? previous : display.hasPreviewAccess();
    }, false);
    return { ...value, display, visible };
  });
  const accessible = () => displays().filter((value) => value.visible());

  // A closing menu hands focus back to the overflow control. After a menu row
  // opened a record, that focus would make this list's split the active one
  // again, so the control lets go of it and focus follows the record, as after
  // other menus that open an item. On touch that could raise the keyboard.
  let overflowControl: HTMLButtonElement | undefined;
  let openedFromMenu = false;
  const moveFocusAfterOpening = () => {
    if (!openedFromMenu) return;
    openedFromMenu = false;
    queueMicrotask(() => {
      overflowControl?.blur();
      if (!isTouchDevice()) globalSplitManager()?.returnFocus();
    });
  };

  return (
    <Show when={accessible().length > 0 || failedDefinitions().length > 0}>
      <div
        class="flex min-w-0 shrink-0 items-center gap-1 text-xs font-normal"
        onPointerDown={(event) => event.stopPropagation()}
        onMouseDown={(event) => event.stopPropagation()}
        onClick={(event) => event.stopPropagation()}
        onKeyDown={(event) => event.stopPropagation()}
      >
        <For each={failedDefinitions()}>
          {(id) => (
            <TaskDependencyErrorPill
              direction={
                id === SYSTEM_PROPERTY_IDS.DEPENDS_ON
                  ? 'blockers'
                  : 'dependents'
              }
              taskId={props.entity.id}
              retrying={props.dependencyLoad?.retrying?.()}
              refresh={() => props.dependencyLoad!.refresh()}
              size="sm"
            />
          )}
        </For>
        <For each={accessible().slice(0, 2)}>
          {(value) => (
            <ReferencePill
              reference={value.reference}
              label={value.label}
              display={value.display}
              compact={props.compact}
            />
          )}
        </For>
        <Show when={accessible().length > 2}>
          <Dropdown placement="bottom-start">
            <Dropdown.Trigger
              ref={overflowControl}
              variant="ghost"
              size="xs"
              aria-label={`Show ${accessible().length - 2} more property values`}
            >
              +{accessible().length - 2}
            </Dropdown.Trigger>
            <Dropdown.Content onCloseAutoFocus={moveFocusAfterOpening}>
              <For each={accessible().slice(2)}>
                {(value) => (
                  <ReferencePill
                    reference={value.reference}
                    label={value.label}
                    display={value.display}
                    compact={false}
                    menu
                    onOpen={() => {
                      openedFromMenu = true;
                    }}
                  />
                )}
              </For>
            </Dropdown.Content>
          </Dropdown>
        </Show>
      </div>
    </Show>
  );
}

function ReferencePill(props: {
  reference: EntityReference;
  label: string;
  display: ReturnType<typeof usePropertyEntityDisplay>;
  compact: boolean;
  menu?: boolean;
  onOpen?: () => void;
}) {
  const display = props.display;
  const open = createCallback((inNewSplit: boolean) => {
    const type = display.blockOrFileType();
    if (!type || !display.hasPreviewAccess()) return;
    openDocument(
      type,
      props.reference.entity_id,
      display.linkParams(),
      inNewSplit
    );
    props.onOpen?.();
  });
  const navHandlers = useSplitNavigationHandler<HTMLButtonElement>((event) => {
    event.stopPropagation();
    open(event.shiftKey);
  });
  // A menu selection carries no event, so Shift is read from the release or
  // key press that makes it.
  let shiftHeld = false;
  const captureSplitIntent = (event: PointerEvent | KeyboardEvent) => {
    shiftHeld = event.shiftKey;
  };
  // A referenced task shows its status, as the task's own row does.
  const lookup = useTaskReferenceLookup();
  const referencedTask = () =>
    props.reference.entity_type === 'TASK'
      ? lookup?.(props.reference.entity_id)
      : undefined;
  // A task's pill sits beside the row's title: a step smaller than the other
  // reference pills. The label stays text-xs and the icon 14px.
  const small = () => props.reference.entity_type === 'TASK';
  // The status icon's source: the list's loaded row first (no read), else the
  // preview this pill already reads (its rich variant carries the Status; the
  // light one only `completed`). One icon box either way: only the icon swaps.
  const taskState = createMemo(
    () => {
      const task = referencedTask();
      if (task)
        return {
          status: getTaskStatus(task),
          completed: task.subType.is_completed,
          blocked: task.isBlocked,
        };
      return display.taskState();
    },
    undefined,
    { equals: deepEqual }
  );
  // The name last known: kept while the read reloads, so the pill neither
  // blanks nor shows a skeleton for a name it already had.
  const shownName = createMemo<string>(
    (previous) => {
      const task = referencedTask();
      if (display.isLoading()) return task?.name || previous;
      return display.name();
    },
    props.reference.entity_type === 'TASK' ? (referencedTask()?.name ?? '') : ''
  );
  const pending = () => display.isLoading() && !shownName();
  const content = () => (
    <>
      <span class="flex size-3.5 shrink-0 items-center justify-center [&_svg]:size-3.5">
        <Show when={taskState()} fallback={display.icon()}>
          {(state) => (
            <TaskStatusIcon
              status={state().status}
              completed={state().completed}
              blocked={state().blocked}
              size="fill"
              decorative
            />
          )}
        </Show>
      </span>
      <Show when={!props.compact}>
        <EntityDisplayName
          name={shownName()}
          loading={pending()}
          class="min-w-0"
        />
      </Show>
    </>
  );
  return (
    <Show
      when={!props.menu}
      fallback={
        <Dropdown.Item
          disabled={pending()}
          onPointerUp={captureSplitIntent}
          onKeyDown={captureSplitIntent}
          onSelect={() => open(shiftHeld)}
        >
          {content()}
        </Dropdown.Item>
      }
    >
      <Tooltip label={`${props.label}: ${shownName()}`}>
        <button
          type="button"
          class={propertyPillClasses({
            variant: 'outline',
            size: small() ? 'xs' : 'sm',
            class: cn('max-w-32', small() && 'h-5.5 px-1.5'),
          })}
          aria-label={`${props.label}: ${shownName()}`}
          disabled={pending()}
          {...navHandlers}
        >
          {content()}
        </button>
      </Tooltip>
    </Show>
  );
}
