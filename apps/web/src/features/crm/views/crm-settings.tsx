import type { ItemDragOverlayData } from '@app/components/app/ItemDragAndDrop';
import { interfaceLanguage, t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretUpIcon from '@icon/system/regular/caret-up.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import DotsSixVerticalIcon from '@icon/system/regular/dots-six-vertical.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  createSortable,
  maybeTransformStyle,
  SortableProvider,
  useDragDropContext,
  useSortableContext,
} from '@thisbeyond/solid-dnd';
import { Button, ConfirmDialog, cn, Tooltip } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Spinner } from '@ui/components/Spinner';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  on,
  onCleanup,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { SettingsSelect } from '../../settings/components/settings-select';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';
import { returnFocusTo } from '../components/return-focus';
import { CrmStageIcon } from '../components/stage-icon';
import { useCrmContext } from '../context/crm-context';
import type { SettingsPlace } from '../context/settings-place';
import { CRM_CURRENCIES, DEFAULT_CRM_CURRENCY } from '../core/team-config';
import {
  MailboxRemovalSettings,
  TrashRemovalSettings,
} from '../mailbox-removal-settings';
import { createStageEditor } from '../primitives/stage-editor';
import { CrmEmailPrivacySettings } from './email-privacy';
import { EmailSyncSection } from './email-sync-settings';
import {
  useCrmPermissions,
  useCurrentTeamQuery,
  useDefaultStages,
  useIsTeamAdmin,
  useReplaceCrmStagesMutation,
  useResetCrmStagesMutation,
  useTeamCrmConfig,
} from './use-crm';

/* ------------------------------------------------------------------ */
/* Default stages for new pipelines                                   */
/* ------------------------------------------------------------------ */

/**
 * Drag data carried by stage row sortables. Distinct from `EntityDragData`
 * so entity drop consumers ignore stage drags. Supplies its own overlay icon.
 */
type StageDragData = ItemDragOverlayData & {
  dragType: 'stage';
  name: string;
};

/**
 * Reordering follows the GOV.UK reorderable list: a drag handle with pointer
 * drag and arrow-key moves on desktop, plain up/down buttons on touch. The
 * pointer sensor in solid-dnd listens to mouse events only, so touch gets the
 * buttons rather than a handle that would fight the page scroll.
 */
function useStageReorderMode(): 'drag' | 'buttons' {
  const canDrag =
    useDragDropContext() !== null && useSortableContext() !== null;
  return canDrag && !isTouchDevice() ? 'drag' : 'buttons';
}

/** Wraps the rows in a sortable context when the app-wide drag provider is present. */
function StageList(props: { ids: string[]; children: JSX.Element }) {
  const dnd = useDragDropContext();
  return (
    <Show when={dnd !== null} fallback={props.children}>
      <SortableProvider ids={props.ids}>{props.children}</SortableProvider>
    </Show>
  );
}

/** Same colored icon pipelines show for a stage. */
function StageIcon(props: { index: number }) {
  return <CrmStageIcon index={props.index} class="size-3.5" />;
}

function StageRow(props: { id: string; label: string; index: number }) {
  return (
    <div class="flex min-h-12 items-center gap-3 px-4 py-3">
      <StageIcon index={props.index} />
      <span class="min-w-0 truncate text-sm text-ink">{props.label}</span>
    </div>
  );
}

/** Reads as plain text until hovered or focused, so the list stays a list. */
function InlineStageInput(props: {
  value: string;
  placeholder: string;
  label: string;
  onInput: (value: string) => void;
  onKeyDown: (e: KeyboardEvent & { currentTarget: HTMLInputElement }) => void;
}) {
  return (
    <input
      type="text"
      value={props.value}
      aria-label={props.label}
      placeholder={props.placeholder}
      onInput={(e) => props.onInput(e.currentTarget.value)}
      onKeyDown={(e) => props.onKeyDown(e)}
      class="-mx-2 h-8 min-w-0 flex-1 truncate rounded-md bg-transparent px-2 text-sm text-ink outline-none transition-colors placeholder:text-ink-placeholder not-touch:hover:bg-hover focus:bg-control focus-visible:ring-2 focus-visible:ring-edge-muted"
    />
  );
}

function StageEditorRow(props: {
  id: string;
  label: string;
  draft: string | undefined;
  index: number;
  count: number;
  pending: boolean;
  onDraft: (value: string | undefined) => void;
  onRename: (value: string) => void;
  onMove: (direction: -1 | 1) => void;
  onDelete: () => void;
  deleteRef: (button: HTMLButtonElement) => void;
}) {
  const value = () => props.draft ?? props.label;
  const hasChanged = () => {
    const edited = props.draft;
    return (
      edited !== undefined &&
      edited.trim() !== '' &&
      edited.trim() !== props.label
    );
  };
  const commit = () => {
    if (!hasChanged() || props.pending) return;
    props.onRename(value().trim());
  };
  const cancel = () => props.onDraft(undefined);
  const isEditing = () => props.draft !== undefined;
  const isLastStage = () => props.count <= 1;
  const isFirst = () => props.index === 0;
  const isLast = () => props.index === props.count - 1;

  const reorderMode = useStageReorderMode();
  const [dndState] = useDragDropContext() ?? [];
  const sortable =
    reorderMode === 'drag'
      ? createSortable(props.id, {
          dragType: 'stage',
          overlayIcon: () => <StageIcon index={props.index} />,
          get name() {
            return props.label;
          },
        } satisfies StageDragData)
      : undefined;

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    if (props.pending) return;
    if (e.key === 'ArrowUp' && !isFirst()) props.onMove(-1);
    if (e.key === 'ArrowDown' && !isLast()) props.onMove(1);
  };

  return (
    <div
      ref={sortable?.ref}
      style={sortable ? maybeTransformStyle(sortable.transform) : undefined}
      class={cn(
        'flex min-h-12 items-center gap-3 px-4 py-2',
        // Shift rows out of the way while a drag is live; snap when it ends
        // so the settled order doesn't animate twice.
        !!dndState?.active.draggable && 'transition-transform',
        sortable?.isActiveDraggable && 'opacity-40'
      )}
    >
      <Show when={sortable}>
        <Tooltip label="Drag to reorder, or use the arrow keys">
          <Button
            {...(sortable?.dragActivators ?? {})}
            aria-label={`Reorder ${props.label}. Press the up or down arrow keys to move it.`}
            variant="ghost"
            size="icon-sm"
            class="-mx-1.5 cursor-grab touch-none text-ink-extra-muted active:cursor-grabbing"
            onKeyDown={handleKeyDown}
          >
            <DotsSixVerticalIcon class="size-4" />
          </Button>
        </Tooltip>
      </Show>
      <StageIcon index={props.index} />
      <InlineStageInput
        value={value()}
        label={`Rename ${props.label}`}
        placeholder="Stage name"
        onInput={(next) => props.onDraft(next)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            commit();
          } else if (e.key === 'Escape') {
            cancel();
            e.currentTarget.blur();
          }
        }}
      />
      <div class="flex shrink-0 items-center gap-0.5">
        <Show when={isEditing()}>
          <Tooltip label="Save">
            <Button
              aria-label="Save stage name"
              variant="primary"
              size="icon-sm"
              disabled={!hasChanged()}
              loading={props.pending}
              onClick={commit}
            >
              <CheckIcon class="size-4" />
            </Button>
          </Tooltip>
          <Tooltip label="Cancel">
            <Button
              aria-label="Cancel rename"
              variant="ghost"
              size="icon-sm"
              disabled={props.pending}
              onClick={cancel}
            >
              <XIcon class="size-4" />
            </Button>
          </Tooltip>
        </Show>
        <Show when={reorderMode === 'buttons'}>
          <Tooltip label="Move up">
            <Button
              aria-label={`Move ${props.label} up`}
              variant="ghost"
              size="icon-sm"
              disabled={props.pending || isFirst()}
              onClick={() => props.onMove(-1)}
            >
              <CaretUpIcon class="size-4" />
            </Button>
          </Tooltip>
          <Tooltip label="Move down">
            <Button
              aria-label={`Move ${props.label} down`}
              variant="ghost"
              size="icon-sm"
              disabled={props.pending || isLast()}
              onClick={() => props.onMove(1)}
            >
              <CaretDownIcon class="size-4" />
            </Button>
          </Tooltip>
        </Show>
        <Tooltip
          label={
            isLastStage() ? 'At least one stage is required' : 'Delete stage'
          }
        >
          <Button
            ref={props.deleteRef}
            aria-label={`Delete ${props.label}`}
            variant="ghost"
            size="icon-sm"
            class="text-ink-extra-muted not-touch:hover:text-failure"
            disabled={props.pending || isLastStage()}
            onClick={() => props.onDelete()}
          >
            <TrashIcon class="size-4" />
          </Button>
        </Tooltip>
      </div>
    </div>
  );
}

export function StagesSection() {
  let customizeButton: HTMLButtonElement | undefined;
  let resetButton: HTMLButtonElement | undefined;
  const deleteButtons = new Map<string, HTMLButtonElement>();
  let deleting = { id: '', index: 0 };
  const defaultStages = useDefaultStages();
  const crmPermissions = useCrmPermissions();
  const teamCrmConfig = useTeamCrmConfig();
  const replaceMutation = useReplaceCrmStagesMutation();
  const resetMutation = useResetCrmStagesMutation();

  const {
    newStageName,
    setNewStageName,
    stageToDelete,
    setStageToDelete,
    showResetModal,
    setShowResetModal,
    canEdit,
    pending,
    loading,
    failed,
    blocked,
    drafts,
    setDrafts,
    orderedStages,
    stageIds,
    announcement,
    handleCustomize,
    handleRename,
    reorder,
    handleMove,
    handleAddStage,
    handleDeleteStage,
    handleReset,
  } = createStageEditor({
    defaultStages,
    crmPermissions,
    teamCrmConfig,
    replaceMutation,
    resetMutation,
  });

  // Settings render inside the app-wide DragDropProvider (ItemDndProvider);
  // register on its events rather than mounting a nested provider.
  const [, dndActions] = useDragDropContext() ?? [];
  dndActions?.onDragEnd(({ draggable, droppable }) => {
    if (draggable.data.dragType !== 'stage') return;
    // Dropping outside the list leaves the order unchanged.
    if (!droppable || droppable.data.dragType !== 'stage') return;
    const ids = stageIds();
    reorder(
      ids.indexOf(String(draggable.id)),
      ids.indexOf(String(droppable.id))
    );
  });

  const editing = () => defaultStages.isCustomized() && canEdit();
  const description = () => {
    const scope =
      "New pipelines start with these stages. Changing them changes no existing pipeline; edit a pipeline's stages from its Stage field.";
    if (loading() || canEdit()) return scope;
    return crmPermissions.permissions().editStages === 'owner'
      ? `${scope} Only the team owner can change them.`
      : `${scope} Only team admins can change them.`;
  };

  return (
    <SettingsSection
      title="Default stages for new pipelines"
      description={description()}
      actions={
        <Show when={canEdit() && !loading() && !failed()}>
          <Show
            when={defaultStages.isCustomized()}
            fallback={
              <Button
                ref={customizeButton}
                variant="secondary"
                size="sm"
                loading={pending()}
                onClick={handleCustomize}
              >
                Customize
              </Button>
            }
          >
            <Button
              ref={resetButton}
              variant="secondary"
              size="sm"
              disabled={blocked()}
              onClick={() => setShowResetModal(true)}
            >
              Reset to defaults
            </Button>
          </Show>
        </Show>
      }
    >
      <SettingsCard>
        <Switch>
          <Match when={failed()}>
            <SettingsRow
              label={
                <span role="alert" class="text-failure">
                  Stages could not be loaded.
                </span>
              }
            >
              <Show when={defaultStages.isError()}>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    fireAndForget(defaultStages.retry(), 'crm-default-stages')
                  }
                >
                  Try again
                </Button>
              </Show>
            </SettingsRow>
          </Match>
          <Match when={loading()}>
            <Skeleton.Root
              label="Loading stages"
              class="flex flex-col px-4 py-2"
            >
              <For each={[96, 120, 80, 104]}>
                {(width) => (
                  <span class="flex h-9 items-center gap-2">
                    <Skeleton.Circle size={4} class="size-2.5" />
                    <Skeleton.Line size="sm" width={width} />
                  </span>
                )}
              </For>
            </Skeleton.Root>
          </Match>
          <Match when={editing()}>
            <StageList ids={stageIds()}>
              <For each={orderedStages()}>
                {(stage, index) => (
                  <StageEditorRow
                    id={stage.id}
                    label={stage.label}
                    draft={drafts[stage.id]}
                    index={index()}
                    count={orderedStages().length}
                    pending={pending()}
                    onDraft={(value) => setDrafts(stage.id, value)}
                    onRename={(label) => handleRename(index(), label)}
                    onMove={(direction) => handleMove(index(), direction)}
                    onDelete={() => {
                      deleting = { id: stage.id, index: index() };
                      setStageToDelete(stage);
                    }}
                    deleteRef={(button) => deleteButtons.set(stage.id, button)}
                  />
                )}
              </For>
            </StageList>
            <div class="flex min-h-12 items-center gap-3 px-4 py-2">
              <PlusIcon class="size-3.5 shrink-0 text-ink-muted" />
              <InlineStageInput
                value={newStageName()}
                label="New stage name"
                placeholder="Add stage"
                onInput={setNewStageName}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') handleAddStage();
                }}
              />
              <Button
                variant="secondary"
                size="sm"
                class="shrink-0"
                disabled={newStageName().trim() === '' || pending()}
                onClick={handleAddStage}
              >
                Add
              </Button>
            </div>
          </Match>
          <Match when={true}>
            <For each={defaultStages.stages()}>
              {(stage, index) => (
                <StageRow id={stage.id} label={stage.label} index={index()} />
              )}
            </For>
          </Match>
        </Switch>
      </SettingsCard>
      <div aria-live="polite" class="sr-only">
        {announcement()}
      </div>

      <ConfirmDialog
        open={!!stageToDelete()}
        onOpenChange={(open) => !open && setStageToDelete(null)}
        title="Delete stage"
        tone="danger"
        confirmLabel="Delete"
        pending={replaceMutation.isPending}
        onConfirm={handleDeleteStage}
        onCloseAutoFocus={returnFocusTo(
          () => deleteButtons.get(deleting.id),
          () => {
            const stages = orderedStages();
            const next = stages[Math.min(deleting.index, stages.length - 1)];
            return next && deleteButtons.get(next.id);
          },
          () => resetButton
        )}
        body={
          <>
            New pipelines no longer start with{' '}
            <span class="font-medium text-ink">
              {stageToDelete()?.label ?? ''}
            </span>
            . Existing pipelines keep their stages.
          </>
        }
      />

      <ConfirmDialog
        open={showResetModal()}
        onOpenChange={setShowResetModal}
        title="Reset default stages"
        tone="danger"
        confirmLabel="Reset"
        pending={resetMutation.isPending}
        onConfirm={handleReset}
        onCloseAutoFocus={returnFocusTo(
          () => resetButton,
          () => customizeButton
        )}
        body={
          <>
            New pipelines start with Macro's default stages again. Existing
            pipelines keep their stages.
          </>
        }
      />
    </SettingsSection>
  );
}

/* ------------------------------------------------------------------ */
/* Deals                                                              */
/* ------------------------------------------------------------------ */

function currencyDisplayNames(locale: string): Intl.DisplayNames | undefined {
  try {
    return new Intl.DisplayNames([locale], { type: 'currency' });
  } catch {
    try {
      return new Intl.DisplayNames(['en'], { type: 'currency' });
    } catch {
      return undefined;
    }
  }
}

function currencyOptionName(
  code: string,
  displayNames: Intl.DisplayNames | undefined
): string {
  try {
    const name = displayNames?.of(code);
    return name && name !== code ? `${code} · ${name}` : code;
  } catch {
    return code;
  }
}

export function DealsSection() {
  const isTeamAdmin = useIsTeamAdmin();
  const settings = useTeamCrmConfig();
  const currency = () =>
    settings.config().defaultCurrency ?? DEFAULT_CRM_CURRENCY;
  const options = createMemo(() => {
    const current = currency();
    const displayNames = currencyDisplayNames(interfaceLanguage());
    const codes: readonly string[] = CRM_CURRENCIES.includes(
      current as (typeof CRM_CURRENCIES)[number]
    )
      ? CRM_CURRENCIES
      : [current, ...CRM_CURRENCIES];
    return codes.map((code) => ({
      id: code,
      name: currencyOptionName(code, displayNames),
    }));
  });
  const changeCurrency = (next: string) => {
    if (!isTeamAdmin() || next === currency()) return;
    settings.update.mutate({ defaultCurrency: next });
  };

  return (
    <SettingsSection title={t('crm.dealsSettingsTitle')} target="Deals">
      <SettingsCard>
        <SettingsRow
          stackOnNarrow
          target="Default currency"
          label={t('crm.defaultCurrency')}
          description={
            isTeamAdmin()
              ? t('crm.defaultCurrencyDescription')
              : t('crm.defaultCurrencyAdminOnly')
          }
        >
          <Show when={settings.update.isPending}>
            <Spinner
              size="sm"
              label={t('crm.savingSettings')}
              class="text-ink-muted"
            />
          </Show>
          <SettingsSelect
            label={t('crm.defaultCurrency')}
            class="min-w-0 flex-1 @[460px]:w-auto @[460px]:min-w-56 @[460px]:max-w-80 @[460px]:flex-none"
            options={options()}
            value={currency()}
            onChange={changeCurrency}
            disabled={
              !isTeamAdmin() ||
              settings.isLoading() ||
              settings.update.isPending
            }
          />
        </SettingsRow>
      </SettingsCard>
    </SettingsSection>
  );
}

/* ------------------------------------------------------------------ */
/* Page                                                               */
/* ------------------------------------------------------------------ */

function NoTeamState() {
  return (
    <SettingsPage title="CRM">
      <SettingsSection>
        <SettingsCard>
          <div class="px-6 py-8 text-center text-sm text-ink-muted">
            Join or create a team to set up the CRM.
          </div>
        </SettingsCard>
      </SettingsSection>
    </SettingsPage>
  );
}

type CrmSettingsProps = {
  onOpenThread?: () => void;
  /** Keeps the open page and an unsaved rules edit across a remount. */
  place?: SettingsPlace;
};

function CrmContent(props: CrmSettingsProps) {
  const { accessState, retryAccess, MemberAccess } = useCrmContext();
  const teamQuery = useCurrentTeamQuery();
  const kept = props.place?.slot<string>('crm.settings.trashRemoval');
  const [trashRemoval, setTrashRemoval] = createSignal(kept?.restored);
  const [viewedRemoval, setViewedRemoval] = createSignal<string>();
  // View takes away the button that opened the removal's page, so the page
  // puts focus on its back link, unless the person has moved focus meanwhile.
  let focusTrashBack = false;
  const trashBack = (element: HTMLButtonElement) => {
    if (!focusTrashBack) return;
    onElementConnect(element, () => {
      if (!focusTrashBack) return;
      focusTrashBack = false;
      const active = document.activeElement;
      if (active && active !== document.body && active.isConnected) return;
      element.focus();
    });
  };
  // The overview is built again once its settings load, so the View keeps
  // taking focus until the person presses a key or the pointer, or scrolls.
  createEffect(
    on(viewedRemoval, (removalId) => {
      if (!removalId) return;
      const settle = () => setViewedRemoval(undefined);
      document.addEventListener('keydown', settle, true);
      document.addEventListener('pointerdown', settle, true);
      document.addEventListener('wheel', settle, {
        capture: true,
        passive: true,
      });
      onCleanup(() => {
        document.removeEventListener('keydown', settle, true);
        document.removeEventListener('pointerdown', settle, true);
        document.removeEventListener('wheel', settle, true);
      });
    })
  );
  if (kept)
    createEffect(on(trashRemoval, (id) => kept.keep(id), { defer: true }));

  return (
    <Show when={teamQuery.data} fallback={<NoTeamState />}>
      <Show when={accessState() !== 'denied' ? trashRemoval() : undefined}>
        {(removalId) => (
          <TrashRemovalSettings
            removalId={removalId()}
            onBack={() => {
              focusTrashBack = false;
              setViewedRemoval(removalId());
              setTrashRemoval(undefined);
            }}
            onRestored={() => {
              focusTrashBack = false;
              setTrashRemoval(undefined);
            }}
            backRef={trashBack}
          />
        )}
      </Show>
      <Show when={!trashRemoval() || accessState() === 'denied'}>
        <CrmEmailPrivacySettings
          onOpenThread={props.onOpenThread}
          place={props.place}
          renderOverview={(content) => (
            <SettingsPage
              title="CRM"
              description={t('crm.policySettingsDescription')}
            >
              <Suspense
                fallback={
                  <Skeleton.Root label="Loading member access">
                    <Skeleton.Box radius="xl" class="h-24 w-full" />
                  </Skeleton.Root>
                }
              >
                <MemberAccess />
              </Suspense>
              {content}
              <Show when={accessState() === 'error'}>
                <SettingsSection>
                  <SettingsCard>
                    <SettingsRow
                      label={
                        <span role="alert" class="text-failure">
                          {t('crm.accessCheckFailed')}
                        </span>
                      }
                    >
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => fireAndForget(retryAccess(), 'crm')}
                      >
                        {t('crm.tryAgain')}
                      </Button>
                    </SettingsRow>
                  </SettingsCard>
                </SettingsSection>
              </Show>
              {/* Only a proven denial removes them; the server decides the rest. */}
              <Show when={accessState() !== 'denied'}>
                <MailboxRemovalSettings
                  onViewRemoval={(removalId) => {
                    focusTrashBack = true;
                    setViewedRemoval(undefined);
                    setTrashRemoval(removalId);
                  }}
                  viewedRemoval={viewedRemoval()}
                />
                <StagesSection />
                <DealsSection />
                <EmailSyncSection />
              </Show>
            </SettingsPage>
          )}
        />
      </Show>
    </Show>
  );
}

export function Crm(props: CrmSettingsProps) {
  return (
    <Suspense
      fallback={
        <Skeleton.Root
          label="Loading CRM settings"
          class="flex flex-col gap-4 p-6"
        >
          <Skeleton.Line size="lg" width={120} />
          <Skeleton.Box radius="xl" class="h-32 w-full" />
          <Skeleton.Box radius="xl" class="h-48 w-full" />
        </Skeleton.Root>
      }
    >
      <CrmContent onOpenThread={props.onOpenThread} place={props.place} />
    </Suspense>
  );
}
