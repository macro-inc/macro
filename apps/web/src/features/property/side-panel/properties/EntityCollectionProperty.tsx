import { t } from '@app/lib/i18n';
import type { BlockAlias, BlockName } from '@core/block';
import { PopupPreview } from '@core/component/DocumentPreview';
import { HoverCard } from '@core/component/HoverCard';
import { openDocument } from '@core/component/LexicalMarkdown/component/core/BlockLink';
import { itemToBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import Plus from '@icon/system/regular/plus.svg';
import DropIcon from '@icon/system/regular/tray-arrow-down.svg';
import DeleteIcon from '@icon/system/regular/x.svg';
import { Property as PropertyNS, useProperty } from '@property';
import { usePropertiesContext } from '@property/context/PropertiesContext';
import { usePropertyEntityLink } from '@property/hooks/usePropertyEntityLink';
import type { Property, PropertyApiValues } from '@property/types';
import { getEntityValues } from '@property/utils';
import { copyEntityReferences } from '@property/utils/copy-entity-references';
import { isAccessiblePreviewItem, useItemPreview } from '@queries/preview';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { Key } from '@solid-primitives/keyed';
import { Button, Layer, TruncatedText } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import { cn } from '@ui/utils/classname';
import {
  batch,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  Show,
  type Signal,
  Switch,
} from 'solid-js';
import { EntityDisplayName } from '../../component/EntityDisplayName';
import { propertyDisplayName } from '../../utils/system-labels';
import { createEntityCollectionDropTarget } from './entity-collection-drop';

type PendingEntityReference = EntityReference & { displayName?: string };

/** A chip keeps its element while its reference object is replaced by a copy. */
function entityReferenceKey(reference: EntityReference) {
  return `${reference.entity_type}:${reference.entity_id}:${reference.specific_message_id ?? ''}`;
}

function sameEntityReference(left: EntityReference, right: EntityReference) {
  return (
    left.entity_id === right.entity_id &&
    left.entity_type === right.entity_type &&
    (left.specific_message_id ?? null) === (right.specific_message_id ?? null)
  );
}

export type CollectionSaveOutcome = 'saved' | 'failed';

export function EntityCollectionProperty(props: {
  entityId: string;
  loading?: boolean;
  onRefresh: (outcome: CollectionSaveOutcome) => Promise<unknown>;
  property: Property;
  /** `onAccepted` runs once the save is accepted locally, before it commits. */
  onSave: (
    property: Property,
    values: PropertyApiValues,
    onAccepted: () => void
  ) => Promise<void>;
  saving: Signal<boolean>;
  /** Row actions shown before the add button; the trash goes here. */
  actionsBeforeAdd: JSX.Element;
  /** Row actions shown after the add button; the pin goes here. */
  actionsAfterAdd: JSX.Element;
}) {
  const ctx = usePropertiesContext();
  const [isSaving, setIsSaving] = props.saving;
  const [confirmedReferences, setConfirmedReferences] =
    createSignal<EntityReference[]>();
  const displayedProperty = createMemo(() => {
    const property = props.property;
    const confirmed = confirmedReferences();
    if (property.valueType !== 'ENTITY' || !confirmed) return property;
    return { ...property, value: confirmed };
  });

  // Retire confirmed edits only after refresh, not during another optimistic save.
  createEffect(() => {
    if (isSaving()) return;
    const confirmed = confirmedReferences();
    if (!confirmed) return;
    const current = getEntityValues(props.property);
    if (current.length !== confirmed.length) return;
    const unmatched = [...current];
    for (const reference of confirmed) {
      const index = unmatched.findIndex((value) =>
        sameEntityReference(value, reference)
      );
      if (index < 0) return;
      unmatched.splice(index, 1);
    }
    setConfirmedReferences(undefined);
  });

  const [pendingReferences, setPendingReferences] = createSignal<
    PendingEntityReference[]
  >([]);
  const [pendingRemovals, setPendingRemovals] = createSignal<EntityReference[]>(
    []
  );
  let latestSave = 0;
  const saveProperty = (
    property: Property,
    values: PropertyApiValues,
    displayName?: string
  ): Promise<void> => {
    if (!ctx.canEdit || property.isMetadata || props.loading || isSaving())
      return Promise.resolve();
    const currentRefs = copyEntityReferences(getEntityValues(property));
    const nextRefs = copyEntityReferences(
      values.valueType === 'ENTITY' ? (values.refs ?? []) : []
    );
    latestSave += 1;
    const save = latestSave;
    batch(() => {
      setPendingReferences(
        nextRefs
          .filter(
            (reference) =>
              !currentRefs.some((current) =>
                sameEntityReference(current, reference)
              )
          )
          .map((reference) => ({ ...reference, displayName }))
      );
      setPendingRemovals(
        currentRefs.filter(
          (reference) =>
            !nextRefs.some((next) => sameEntityReference(next, reference))
        )
      );
      setIsSaving(true);
    });

    // The server commit can wait minutes behind older queued writes, so the
    // row shows the new values and unlocks as soon as the save is accepted
    // locally, and the returned promise settles then too: an open picker
    // closes and drops its own copy of the values. The commit finishes in the
    // background. A later save of this row then owns its state.
    return new Promise<void>((resolve, reject) => {
      let accepted = false;
      const accept = () => {
        if (accepted) return;
        accepted = true;
        if (save === latestSave) {
          batch(() => {
            setConfirmedReferences(nextRefs);
            setPendingReferences([]);
            setPendingRemovals([]);
            setIsSaving(false);
          });
        }
        resolve();
      };

      const commit = async () => {
        try {
          await props.onSave(
            property,
            values.valueType === 'ENTITY'
              ? { ...values, refs: nextRefs.length > 0 ? nextRefs : null }
              : values,
            accept
          );
        } catch (error) {
          // The save's own error handling has told the user. An accepted row
          // is already unlocked and may be mid-removal: only its values go
          // back to what is stored.
          if (save === latestSave) {
            batch(() => {
              setConfirmedReferences(undefined);
              if (accepted) return;
              setPendingReferences([]);
              setPendingRemovals([]);
              setIsSaving(false);
            });
          }
          reject(error);
          await props.onRefresh('failed');
          return;
        }
        accept();
        await props.onRefresh('saved');
      };

      fireAndForget(commit(), 'property-collection-save');
    });
  };

  return (
    <PropertyNS.Root
      property={displayedProperty()}
      canEdit={ctx.canEdit}
      onSave={saveProperty}
    >
      <EntityCollectionPropertyBody
        entityId={props.entityId}
        loading={props.loading}
        pendingReferences={pendingReferences()}
        pendingRemovals={pendingRemovals()}
        onSave={saveProperty}
        property={displayedProperty()}
        saving={props.saving}
        actionsBeforeAdd={props.actionsBeforeAdd}
        actionsAfterAdd={props.actionsAfterAdd}
      />
      <PropertyNS.PopoverEditor
        entitySelfFilter={{
          entityType: ctx.entityType,
          blockId: props.entityId,
        }}
      />
    </PropertyNS.Root>
  );
}

function EntityCollectionPropertyBody(props: {
  entityId: string;
  loading?: boolean;
  pendingReferences: PendingEntityReference[];
  pendingRemovals: EntityReference[];
  onSave: (
    property: Property,
    values: PropertyApiValues,
    displayName?: string
  ) => Promise<void>;
  property: Property;
  saving: Signal<boolean>;
  actionsBeforeAdd: JSX.Element;
  actionsAfterAdd: JSX.Element;
}) {
  const ctx = usePropertiesContext();
  const propertyCtx = useProperty();
  const entities = () => getEntityValues(props.property);
  const pendingReference = (reference: EntityReference) =>
    props.pendingReferences.find((pending) =>
      sameEntityReference(pending, reference)
    );
  const isPending = (reference: EntityReference) =>
    Boolean(pendingReference(reference));
  const isPendingRemoval = (reference: EntityReference) =>
    props.pendingRemovals.some((removed) =>
      sameEntityReference(removed, reference)
    );
  const displayedEntities = () => [
    ...entities().filter(
      (reference) => !isPending(reference) && !isPendingRemoval(reference)
    ),
    ...props.pendingReferences,
  ];
  const hasItems = () => displayedEntities().length > 0;
  const isReadOnly = () => !ctx.canEdit || props.property.isMetadata;
  const [isSaving] = props.saving;
  const dropTarget = createEntityCollectionDropTarget({
    property: () => props.property,
    selfId: () => props.entityId,
    selfType: () => ctx.entityType,
    disabled: () =>
      Boolean(
        isReadOnly() || props.loading || isSaving() || propertyCtx.editorOpen()
      ),
    onDrop: (reference, name) =>
      saveReferences([...entities(), reference], name),
  });
  const isDraggingOver = () => dropTarget?.isOver() ?? false;
  const canDrop = () => dropTarget?.canDrop() ?? false;
  const isDragging = () => dropTarget?.isDragging() ?? false;
  const showDropZone = () => isDraggingOver();
  const handleAdd: JSX.EventHandler<HTMLButtonElement, MouseEvent> = (
    event
  ) => {
    event.stopPropagation();
    if (isReadOnly() || props.loading || isSaving()) return;
    propertyCtx.openEditor(event.currentTarget);
  };

  const saveReferences = (refs: EntityReference[], displayName?: string) =>
    props.onSave(
      props.property,
      {
        valueType: 'ENTITY',
        refs: refs.length > 0 ? refs : null,
      },
      displayName
    );

  const handleRemoveEntity = (reference: EntityReference) =>
    saveReferences(
      entities().filter((entity) => !sameEntityReference(entity, reference))
    );

  return (
    <div
      ref={(element) => dropTarget?.ref(element)}
      role="group"
      aria-label={propertyDisplayName(props.property)}
      class={cn(
        'group/property-row grid min-h-7 min-w-0 items-center gap-x-3',
        hasItems()
          ? 'grid-cols-[minmax(0,1fr)_auto]'
          : 'grid-cols-[minmax(var(--sidepanel-label-width,auto),max-content)_minmax(max-content,1fr)]'
      )}
    >
      <span
        class={cn(
          'flex min-w-0 items-center gap-1.5 transition-colors duration-150 motion-reduce:transition-none',
          canDrop() ? 'text-accent' : 'text-ink-muted'
        )}
      >
        <TruncatedText
          class="min-w-0"
          text={propertyDisplayName(props.property)}
        />
        <Show when={canDrop()}>
          <DropIcon class="size-3.5 shrink-0" aria-hidden="true" />
        </Show>
      </span>
      {/* The add button stays one element when the first item arrives, since
          an open picker is anchored to it; only the trash moves. */}
      <div class="flex min-w-0 items-center gap-0.5">
        <Show when={hasItems()}>{props.actionsBeforeAdd}</Show>
        <Show when={!isReadOnly()}>
          <Button
            type="button"
            variant="ghost"
            size={hasItems() ? 'icon-xs' : 'xs'}
            class={cn(
              'text-ink-extra-muted keyboard:not-data-disabled:focus-visible:text-ink',
              isDragging() && 'invisible'
            )}
            aria-label={t('taskProperties.addNamed', {
              property: propertyDisplayName(props.property),
            })}
            tooltip={
              hasItems()
                ? t('taskProperties.addNamed', {
                    property: propertyDisplayName(props.property),
                  })
                : undefined
            }
            disabled={props.loading || isSaving() || isDragging()}
            onClick={handleAdd}
          >
            <Plus class="size-4" />
            <Show when={!hasItems()}>{t('common.add')}</Show>
          </Button>
        </Show>
        <div
          class={cn(
            'flex shrink-0 items-center gap-0.5',
            !hasItems() && 'ml-auto'
          )}
        >
          <Show when={!hasItems()}>{props.actionsBeforeAdd}</Show>
          {props.actionsAfterAdd}
        </div>
      </div>
      <div class="col-span-2 min-w-0">
        <div
          class={cn(
            'flex flex-wrap gap-1.5 rounded-lg transition-colors duration-300 motion-reduce:transition-none',
            hasItems() && 'mt-1 outline-1 outline-dashed outline-offset-2',
            hasItems() && showDropZone()
              ? 'bg-accent/10 outline-accent'
              : 'outline-transparent'
          )}
          aria-busy={isSaving()}
        >
          <Key each={displayedEntities()} by={entityReferenceKey}>
            {(entityRef) => (
              <NonUserEntityChip
                property={props.property}
                entityId={entityRef().entity_id}
                entityType={entityRef().entity_type}
                specificMessageId={entityRef().specific_message_id}
                pending={isPending(entityRef())}
                pendingLabel={pendingReference(entityRef())?.displayName}
                canEdit={!isReadOnly() && !props.loading && !isSaving()}
                onRemove={() =>
                  fireAndForget(
                    handleRemoveEntity(entityRef()),
                    'property-collection-remove'
                  )
                }
              />
            )}
          </Key>
        </div>
        <span
          class="sr-only"
          role="status"
          aria-live="polite"
          aria-atomic="true"
        >
          {props.pendingReferences.length > 0 ? t('common.addingItem') : ''}
        </span>
        <Show when={!hasItems()}>
          <div
            aria-hidden={!showDropZone()}
            class={cn(
              'grid transition-all duration-300 ease-out motion-reduce:transition-none',
              showDropZone()
                ? 'grid-rows-[1fr] opacity-100'
                : 'grid-rows-[0fr] opacity-0'
            )}
          >
            <div class="min-h-0 overflow-hidden">
              <div class="mt-1 flex h-12 items-center justify-center gap-2 rounded-lg border border-dashed border-accent bg-accent/10 text-xs text-accent">
                <DropIcon class="size-4 shrink-0" aria-hidden="true" />
                <span>{t('common.dropToAdd')}</span>
              </div>
            </div>
          </div>
        </Show>
      </div>
    </div>
  );
}

/**
 * One value of a collection. Its name opens the item (Shift: a new split) and
 * never the picker, which belongs to the row's Add button.
 */
function NonUserEntityChip(props: {
  property: Property;
  entityId: string;
  entityType: EntityType;
  specificMessageId?: string | null;
  pending?: boolean;
  canEdit?: boolean;
  pendingLabel?: string;
  onRemove?: () => void;
}) {
  const { display, canOpen, open } = usePropertyEntityLink(() => ({
    entity_id: props.entityId,
    entity_type: props.entityType,
    specific_message_id: props.specificMessageId,
  }));
  const { name, icon, isLoading } = display;
  const previewBlockType = () =>
    getDocumentPreviewFallbackBlockType(props.entityType);
  const isDocumentPreviewEntity = () =>
    props.entityType === 'DOCUMENT' || props.entityType === 'TASK';
  const navHandlers = useSplitNavigationHandler<HTMLButtonElement>(open);

  return (
    <Layer depth={3}>
      <div
        class="group/collection-item relative inline-flex min-w-0 max-w-full border h-7 touch:h-9 items-stretch border-edge-muted rounded-md bg-surface text-ink overflow-clip"
        aria-busy={props.pending || undefined}
      >
        <Switch
          fallback={
            // Nothing to open: a person, a call record, a calendar event.
            <span class="flex min-w-0 max-w-full items-center gap-1.5 px-2">
              <span class="shrink-0 flex items-center">{icon()}</span>
              <EntityDisplayName
                name={name()}
                loading={isLoading()}
                class="min-w-0"
              />
            </span>
          }
        >
          <Match when={props.pending}>
            <span class="flex min-w-0 items-center gap-1.5 px-2 text-ink-muted">
              <span class="shrink-0 flex items-center">{icon()}</span>
              <span class="min-w-0 truncate">
                {props.pendingLabel ?? name()}
              </span>
              <Spinner size="sm" decorative class="size-3.5" />
            </span>
          </Match>
          <Match when={isDocumentPreviewEntity()}>
            <DocumentEntityChipButton
              entityId={props.entityId}
              fallbackBlockType={previewBlockType()}
              icon={icon()}
              name={name()}
            />
          </Match>
          <Match when={canOpen()}>
            <button
              type="button"
              class="flex min-w-0 max-w-full items-center gap-1.5 px-2 text-left"
              {...navHandlers}
            >
              <span class="shrink-0 flex items-center">{icon()}</span>
              <EntityDisplayName
                name={name()}
                loading={isLoading()}
                class="min-w-0"
              />
            </button>
          </Match>
        </Switch>
        <Show when={!props.pending && props.canEdit && props.onRemove}>
          {/* Overlays the name's end on hover; on touch it is always shown, so it
              takes its own space instead of covering the name. */}
          <div class="absolute inset-y-0 right-0 flex shrink-0 border-l border-edge-muted bg-surface pointer-events-none opacity-0 not-touch:group-hover/collection-item:pointer-events-auto not-touch:group-hover/collection-item:opacity-100 group-focus-within/collection-item:pointer-events-auto group-focus-within/collection-item:opacity-100 touch:static touch:pointer-events-auto touch:opacity-100">
            <Button
              variant="ghost"
              type="button"
              size="icon-sm"
              class="flex w-6 p-1 h-full shrink-0 rounded-none text-ink-muted not-disabled:hover:text-failure-ink"
              onClick={(event) => {
                event.stopPropagation();
                props.onRemove?.();
              }}
              aria-label={t('taskProperties.removeNamed', { name: name() })}
            >
              <DeleteIcon class="size-3.5 touch:size-4 shrink-0 pointer-events-none" />
            </Button>
          </div>
        </Show>
      </div>
    </Layer>
  );
}

function DocumentEntityChipButton(props: {
  entityId: string;
  fallbackBlockType: BlockName | BlockAlias | undefined;
  icon: JSX.Element;
  name: string;
}) {
  const [item] = useItemPreview(() => ({
    id: props.entityId,
    type: 'document',
  }));
  const blockType = () => {
    const preview = item();
    if (isAccessiblePreviewItem(preview)) {
      return itemToBlockName(preview);
    }
    return props.fallbackBlockType;
  };
  const navHandlers = useSplitNavigationHandler<HTMLButtonElement>((event) => {
    const targetBlockType = blockType();
    if (!targetBlockType) return;
    event.stopPropagation();
    openDocument(targetBlockType, props.entityId, {}, event.shiftKey);
  });

  return (
    <button
      type="button"
      class="flex min-w-0 max-w-full items-center gap-1.5 px-2 text-left"
      {...navHandlers}
    >
      <span class="shrink-0 flex items-center">{props.icon}</span>
      <HoverCard
        trigger={<span class="truncate">{props.name}</span>}
        content={
          <PopupPreview
            mouseEnter={() => {}}
            mouseLeave={() => {}}
            documentInfo={{
              id: props.entityId,
              name: props.name,
              type: blockType() ?? 'unknown',
              params: {},
              isOpenable: true,
            }}
          />
        }
        triggerClass="min-w-0 truncate"
      />
    </button>
  );
}

function getDocumentPreviewFallbackBlockType(
  entityType: EntityType
): BlockName | BlockAlias | undefined {
  if (entityType === 'TASK') return 'task';
  if (entityType === 'DOCUMENT') return undefined;
  return undefined;
}
