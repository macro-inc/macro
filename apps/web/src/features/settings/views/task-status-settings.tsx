import { useBeforeLeave } from '@app/lib/split-router';
import { fireAndForget } from '@core/util/fireAndForget';
import type { TaskCompletionSettings } from '@service-properties/generated/schemas/taskCompletionSettings';
import { createMemo, For, Show } from 'solid-js';
import {
  LiftedStatusRow,
  StatusCardFooter,
  StatusCategoryHeader,
  StatusDropSlot,
  StatusRow,
} from '../components/status-card';
import {
  categoryRows,
  placeStatus,
  STATUS_CATEGORIES,
} from '../core/status-editor';
import type { StatusCardState } from '../primitives/create-status-card';
import { createStatusDrag } from '../primitives/create-status-drag';
import { useStatusCatalogAdapter } from './shared/status-catalog-binding';
import {
  type LeaveGuard,
  TaskStatusSettingsPage,
} from './shared/task-status-page';

/** One statuses card on desktop: categories of rows, drag, and the footer. */
export function StatusCard(props: { card: StatusCardState }) {
  const card = props.card;
  let container: HTMLDivElement | undefined;
  const categoryOf = (id: string) =>
    card.draft().find((status) => status.id === id)?.category;
  const drag = createStatusDrag({
    container: () => container,
    enabled: card.editable,
    canChangeCategory: card.movesAcrossCategories,
    categoryOf,
    onDrop: (id, target) =>
      card.actions.place(id, target.category, target.index),
  });
  // While dragging, the card shows where the row will land.
  const shown = createMemo(() => {
    const current = drag.drag();
    if (!current || current.target.refused) return card.draft();
    return placeStatus(
      card.draft(),
      current.id,
      current.target.category,
      current.target.index
    );
  });
  // Rows are keyed by id: every edit copies the draft, and keying by object
  // would remount a row, and its rename field, on each keystroke.
  const byId = createMemo(
    () => new Map(shown().map((status) => [status.id, status]))
  );
  const lifted = () => {
    const current = drag.drag();
    return current && card.draft().find((status) => status.id === current.id);
  };

  return (
    <div
      ref={container}
      data-settings-target="task-statuses"
      class="flex flex-col gap-4 rounded-[28px] bg-composer p-3 text-composer-ink glass-input light-mode:composer-shadow touch:border touch:border-edge-muted"
    >
      <For each={STATUS_CATEGORIES}>
        {(category) => (
          <div data-status-category={category} class="flex flex-col gap-0.5">
            <StatusCategoryHeader
              category={category}
              canEdit={card.editable()}
              canAdd={card.canAdd()}
              highlighted={
                drag.drag()?.target.category === category &&
                categoryOf(drag.drag()?.id ?? '') !== category
              }
              onAdd={() => card.actions.add(category)}
            />
            <For each={categoryRows(shown(), category).map((row) => row.id)}>
              {(id) => (
                <Show
                  when={drag.drag()?.id !== id}
                  fallback={
                    <StatusDropSlot
                      refused={drag.drag()?.target.refused ?? false}
                    />
                  }
                >
                  <Show when={byId().get(id)}>
                    {(status) => (
                      <StatusRow
                        status={status()}
                        canEdit={card.editable()}
                        isNew={status().isNew}
                        changed={card.changed().has(id)}
                        deletable={card.deletable(id)}
                        handle={drag.handle(id)}
                        onMove={(direction) => card.actions.move(id, direction)}
                        onRename={(label) => card.actions.rename(id, label)}
                        onColor={(color) => card.actions.color(id, color)}
                        onDelete={() => card.actions.remove(id)}
                      />
                    )}
                  </Show>
                </Show>
              )}
            </For>
          </div>
        )}
      </For>
      <Show when={card.dirty() && !drag.drag()}>
        <StatusCardFooter
          pending={card.saving()}
          canSave={card.canSave()}
          error={card.error()}
          onCancel={card.cancel}
          onSave={() => fireAndForget(card.save(), 'task-status-save')}
        />
      </Show>
      <Show when={drag.drag()}>
        {(current) => (
          <Show when={lifted()}>
            {(status) => <LiftedStatusRow drag={current()} status={status()} />}
          </Show>
        )}
      </Show>
    </div>
  );
}

/**
 * Task statuses in desktop Settings: leaving goes through the split router's
 * leave guards.
 */
export function TaskStatusSettings(props: {
  team: TaskCompletionSettings | null | undefined;
}) {
  let current: LeaveGuard | undefined;
  // A settings tab is a route param: switching tabs keeps Settings mounted.
  useBeforeLeave(({ signal }) => current?.(signal) ?? true, { params: true });
  return (
    <TaskStatusSettingsPage
      card={StatusCard}
      adapter={useStatusCatalogAdapter(() => props.team)}
      registerLeave={(guard) => {
        current = guard;
        return () => {
          if (current === guard) current = undefined;
        };
      }}
    />
  );
}
