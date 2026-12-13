import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import type { TaskCompletionSettings } from '@service-properties/generated/schemas/taskCompletionSettings';
import { Button, Input, selectTriggerClasses } from '@ui';
import { createMemo, createSignal, createUniqueId, For, Show } from 'solid-js';
import { SettingsSelect } from '../../components/settings-select';
import {
  categoryLabel,
  LiftedStatusRow,
  StatusCardFooter,
  StatusCategoryHeader,
  StatusColorChoices,
  StatusDropSlot,
  StatusGlyph,
  StatusRowHandle,
  UnsavedDot,
} from '../../components/status-card';
import { useMobileSettingsLeaveGuard } from '../../context/mobile-settings';
import {
  categoryRows,
  type EditableStatus,
  placeStatus,
  STATUS_CATEGORIES,
} from '../../core/status-editor';
import { SettingsCard, SettingsPage, SettingsRow } from '../../primitives';
import type { StatusCardState } from '../../primitives/create-status-card';
import { createStatusDrag } from '../../primitives/create-status-drag';
import { useStatusCatalogAdapter } from '../shared/status-catalog-binding';
import { TaskStatusSettingsPage } from '../shared/task-status-page';

/**
 * A status opened on a phone: its name, the colour grid, its category and
 * Delete status. A disabled Delete shows why under it; tapping a category
 * that cannot change adds its reason there too.
 */
function MobileStatusPage(props: {
  card: StatusCardState;
  status: EditableStatus;
  onClose: () => void;
}) {
  const card = props.card;
  const reasonId = createUniqueId();
  const deletable = () => card.deletable(props.status.id);
  const movable = () => card.movesAcrossCategories(props.status.id);
  const [categoryTapped, setCategoryTapped] = createSignal(false);
  const reasons = createMemo(() => {
    const shown = new Set<string>();
    if (!deletable()) shown.add(t('settingsTasks.categoryNeedsStatus'));
    const block = card.categoryBlock(props.status.id);
    if (categoryTapped() && block)
      shown.add(
        block === 'saved'
          ? t('settingsTasks.categoryKept')
          : t('settingsTasks.categoryNeedsStatus')
      );
    return [...shown];
  });
  const categoryOptions = () =>
    STATUS_CATEGORIES.map((category) => ({
      id: category,
      name: categoryLabel(category),
    }));

  return (
    <div class="absolute inset-0 z-10 bg-panel">
      <SettingsPage
        title={props.status.label || t('settingsTasks.name')}
        onBack={props.onClose}
        backLabel={t('settingsTasks.statuses')}
        showTitleInSheet
      >
        <SettingsCard>
          <div class="flex min-h-13 items-center gap-3 px-4">
            <StatusGlyph status={props.status} />
            <Input
              type="text"
              variant="bare"
              size="xl"
              value={props.status.label}
              disabled={!card.editable()}
              placeholder={t('settingsTasks.name')}
              aria-label={t('settingsTasks.name')}
              maxLength={200}
              autofocus={!props.status.label}
              class="flex-1 px-0"
              onInput={(event) =>
                card.actions.rename(props.status.id, event.currentTarget.value)
              }
            />
          </div>
        </SettingsCard>
        <Show when={card.editable()}>
          <SettingsCard class="p-3">
            <StatusColorChoices
              inline
              status={props.status}
              onChange={(color) => card.actions.color(props.status.id, color)}
            />
          </SettingsCard>
        </Show>
        <SettingsCard>
          <SettingsRow label={t('settingsTasks.category')} muted={!movable()}>
            <Show
              when={card.editable() && !movable()}
              fallback={
                <SettingsSelect
                  label={t('settingsTasks.category')}
                  disabled={!card.editable()}
                  value={props.status.category}
                  options={categoryOptions()}
                  onChange={(id) => {
                    const category = STATUS_CATEGORIES.find(
                      (value) => value === id
                    );
                    if (!category) return;
                    card.actions.place(
                      props.status.id,
                      category,
                      categoryRows(card.draft(), category).length
                    );
                  }}
                  triggerClass="settings-input"
                />
              }
            >
              {/* A disabled select swallows taps, so an unavailable category
                  is a button that only explains itself. */}
              <button
                type="button"
                aria-disabled="true"
                aria-label={t('settingsTasks.category')}
                aria-describedby={categoryTapped() ? reasonId : undefined}
                class={selectTriggerClasses('settings-input min-w-0 w-full')}
                onClick={() => setCategoryTapped(true)}
              >
                <span class="min-w-0 flex-1 truncate">
                  {categoryLabel(props.status.category)}
                </span>
                <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
              </button>
            </Show>
          </SettingsRow>
        </SettingsCard>
        <Show when={card.editable()}>
          <div class="flex flex-col gap-2">
            <SettingsCard>
              <Button
                variant="danger-ghost"
                size="xl"
                fullWidth
                disabled={!deletable()}
                class="justify-start px-4"
                onClick={() => {
                  // Close first: removing the status unmounts this page.
                  const id = props.status.id;
                  props.onClose();
                  card.actions.remove(id);
                }}
              >
                {t('settingsTasks.deleteStatus')}
              </Button>
            </SettingsCard>
            <Show when={reasons().length > 0}>
              <div id={reasonId} class="flex flex-col gap-1 px-4">
                <For each={reasons()}>
                  {(reason) => <p class="text-sm text-ink-muted">{reason}</p>}
                </For>
              </div>
            </Show>
          </div>
        </Show>
      </SettingsPage>
    </div>
  );
}

/** A phone row: handle always visible, tap opens the status. */
function MobileStatusRow(props: {
  card: StatusCardState;
  status: EditableStatus;
  handle: ReturnType<ReturnType<typeof createStatusDrag>['handle']>;
  onOpen: () => void;
}) {
  const card = props.card;
  return (
    <div
      data-status-row={props.status.id}
      class="relative flex h-13 items-center rounded-[31px] pl-3"
    >
      <Show when={card.editable()}>
        <StatusRowHandle
          name={props.status.label}
          handle={props.handle}
          onMove={(direction) => card.actions.move(props.status.id, direction)}
        />
      </Show>
      <Button
        variant="row"
        size="xl"
        aria-label={t('settingsTasks.editStatus', { name: props.status.label })}
        class="h-full min-w-0 flex-1 justify-start gap-3 pr-3 pl-0 text-left"
        onClick={() => props.onOpen()}
      >
        <span class="flex size-7 shrink-0 items-center justify-center">
          <StatusGlyph status={props.status} />
        </span>
        <span class="min-w-0 truncate text-base text-ink">
          {props.status.label || t('settingsTasks.name')}
        </span>
        <Show when={card.changed().has(props.status.id)}>
          <UnsavedDot />
        </Show>
        <span class="flex-1" />
        <Show when={card.editable()}>
          <CaretRightIcon class="size-4 shrink-0 text-ink-extra-muted" />
        </Show>
      </Button>
    </div>
  );
}

/** One statuses card on a phone. */
export function MobileStatusCard(props: { card: StatusCardState }) {
  const card = props.card;
  const [opened, setOpened] = createSignal<string>();
  let container: HTMLDivElement | undefined;
  const status = (id: string | undefined) =>
    id ? card.draft().find((row) => row.id === id) : undefined;
  const drag = createStatusDrag({
    container: () => container,
    enabled: card.editable,
    canChangeCategory: card.movesAcrossCategories,
    categoryOf: (id) => status(id)?.category,
    onDrop: (id, target) =>
      card.actions.place(id, target.category, target.index),
  });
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
  // Keyed by id so an edit does not remount every row.
  const byId = createMemo(() => new Map(shown().map((row) => [row.id, row])));

  return (
    <>
      <div
        ref={container}
        data-settings-target="task-statuses"
        class="flex flex-col gap-4 rounded-[35px] border border-edge-muted bg-composer p-3 text-composer-ink"
      >
        <For each={STATUS_CATEGORIES}>
          {(category) => (
            <div data-status-category={category} class="flex flex-col gap-0.5">
              <StatusCategoryHeader
                category={category}
                canEdit={card.editable()}
                canAdd={card.canAdd()}
                onAdd={() => {
                  const added = card.actions.add(category);
                  if (added) setOpened(added);
                }}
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
                      {(row) => (
                        <MobileStatusRow
                          card={card}
                          status={row()}
                          handle={drag.handle(id)}
                          onOpen={() => setOpened(id)}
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
            <Show when={status(current().id)}>
              {(row) => <LiftedStatusRow drag={current()} status={row()} />}
            </Show>
          )}
        </Show>
      </div>
      <Show when={status(opened())}>
        {(row) => (
          <MobileStatusPage
            card={card}
            status={row()}
            onClose={() => {
              // A new status left without a name is not kept.
              if (row().isNew && !row().label.trim())
                card.actions.remove(row().id);
              setOpened(undefined);
            }}
          />
        )}
      </Show>
    </>
  );
}

/** Task statuses in the phone settings sheet: back, close and drag-down ask first. */
export function MobileTaskStatusSettings(props: {
  team: TaskCompletionSettings | null | undefined;
}) {
  const register = useMobileSettingsLeaveGuard();
  return (
    <TaskStatusSettingsPage
      card={MobileStatusCard}
      adapter={useStatusCatalogAdapter(() => props.team)}
      registerLeave={register}
    />
  );
}
