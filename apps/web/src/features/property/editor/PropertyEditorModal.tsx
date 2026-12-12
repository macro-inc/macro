import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createControlledOpenSignal } from '@core/util/createControlledOpenSignal';
import { useDateSearch } from '@core/util/dateSearch/useDateSearch';
import { fireAndForget } from '@core/util/fireAndForget';
import { fuzzyFilter } from '@core/util/fuzzy';
import {
  type ListNavActions,
  useListKeyBindings,
} from '@core/util/useListKeyBindings';
import { isTaskEntity } from '@entity';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import CircleDashedEmpty from '@icon/system/regular/circle-dashed.svg';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PropertiesIcon from '@icon/system/regular/sliders-horizontal.svg';
import TagIcon from '@icon/system/regular/tag-simple.svg';
import { CreatePropertyModal } from '@property/component/modal/CreatePropertyModal';
import { PropertyValueIcon } from '@property/component/propertyValue';
import { OptionCheckBox } from '@property/editors/selectors/OptionCheckBox';
import { usePropertySelection } from '@property/hooks';
import { canTagEntity, useDocTags } from '@property/tags';
import { TagDot } from '@property/tags/TagDot';
import {
  TagEditorDialog,
  type TagEditorDialogMode,
} from '@property/tags/TagEditorDialog';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '@property/types';
import {
  ERROR_MESSAGES,
  macroEntityToPropertyEntityType,
  PropertyDataTypeIcon,
  toPropertyApiValue,
  toPropertyDefinitionDomain,
} from '@property/utils';
import { fetchPropertyDefinitionWithOptions } from '@queries/properties/definitions';
import {
  useBulkUpdateEntityPropertyOptionsMutation,
  useEntityPropertiesQuery,
} from '@queries/properties/entity';
import { useTagsQuery } from '@queries/properties/tags';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';
import type { PropertyDefinitionDetailResponse } from '@service-properties/generated/schemas/propertyDefinitionDetailResponse';
import type { PropertyDefinitionResponse } from '@service-properties/generated/schemas/propertyDefinitionResponse';
import type { PropertyDefinitionWithOptions } from '@service-properties/generated/schemas/propertyDefinitionWithOptions';
import type { PropertyOptionResponse } from '@service-properties/generated/schemas/propertyOptionResponse';
import type { TagScope } from '@service-properties/generated/schemas/tagScope';
import { mergeRefs } from '@solid-primitives/refs';
import {
  Button,
  CommandMenuEmptyState,
  CommandMenuList,
  CommandMenuSearchInput,
  CommandMenuShell,
  createCommandListController,
  Dialog,
  Hotkey,
} from '@ui';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  Match,
  on,
  onCleanup,
  onMount,
  type Setter,
  Show,
  Switch,
} from 'solid-js';
import { PickerRowsSkeleton } from '../editors/picker-skeleton';
import { outsideTeamEntity } from '../editors/selectors/outside-assignees';
import {
  propertyDisplayName,
  propertyNameInSentence,
} from '../utils/system-labels';
import { EntityPropertyEditor } from './entity-property-editor';
import { createGuardedHighlight } from './guarded-highlight';
import { useAllProperties } from './hooks/useAllProperties';
import { useSavePropertyForMultiEntitites } from './hooks/useSaveProperties';
import { LinkPropertyEditor } from './link-property-editor';
import { type SavedValueState, SavedValueStatus } from './saved-value-status';
import {
  BooleanPropertyEditor,
  ScalarPropertyEditor,
} from './scalar-property-editor';
import { isScalarPropertyType } from './scalar-value';
import {
  closePropertyEditor,
  hasPropertyEditorPropertyAddedHandler,
  notifyPropertyEditorPropertyAdded,
  type PropertyEditorEntity,
  type PropertyEditorState,
  propertyEditorOpen,
  propertyEditorState,
  setPropertyEditorMode,
  setPropertyEditorTarget,
} from './state/propertyEditor';

type TagOptionItem = {
  scope: TagScope;
  definition: PropertyDefinitionDetailResponse;
  option: PropertyOptionResponse;
};

type EntityTagIdsByDefinition = Map<string, Map<string, string[]>>;
type DocTags = ReturnType<typeof useDocTags>;

function tagOptionLabel(option: PropertyOptionResponse): string {
  return option.value.type === 'string' ? option.value.value : '';
}

function tagDefinitionDomain(
  definition: PropertyDefinitionDetailResponse
): PropertyDefinitionDomain {
  return {
    id: definition.id,
    displayName: definition.displayName,
    valueType: 'TAG',
    isMultiSelect: true,
    isMetadata: definition.isMetadata,
    isSystem: definition.isSystem,
    owner: definition,
    createdAt: definition.createdAt ?? new Date().toISOString(),
    updatedAt: definition.updatedAt ?? new Date().toISOString(),
  };
}

function entityTagIdsByDefinition(
  entities: PropertyEditorEntity[],
  fetchedProperties?: { entityId: string; properties: Property[] }
): EntityTagIdsByDefinition {
  const byEntity = new Map<string, Map<string, string[]>>();

  for (const entity of entities) {
    const byDefinition = new Map<string, string[]>();

    if (fetchedProperties?.entityId === entity.id) {
      for (const property of fetchedProperties.properties) {
        if (property.valueType === 'SELECT_STRING' && property.value) {
          byDefinition.set(property.propertyDefinitionId, property.value);
        }
      }
    } else {
      const properties = 'properties' in entity ? entity.properties : undefined;
      for (const property of properties ?? []) {
        if (property.value?.type === 'SelectOption') {
          byDefinition.set(property.definition.id, property.value.value);
        }
      }
    }

    byEntity.set(entity.id, byDefinition);
  }

  return byEntity;
}

function getTagIds(
  byEntity: EntityTagIdsByDefinition,
  entityId: string,
  definitionId: string
) {
  return byEntity.get(entityId)?.get(definitionId) ?? [];
}

function docTagIdsByDefinition(
  entityId: string,
  docTags: DocTags
): EntityTagIdsByDefinition {
  const byDefinition = new Map<string, string[]>();
  for (const tag of docTags.appliedTags()) {
    const current = byDefinition.get(tag.propertyDefinitionId) ?? [];
    byDefinition.set(tag.propertyDefinitionId, [...current, tag.optionId]);
  }
  return new Map([[entityId, byDefinition]]);
}

function propertyIdentity(property: Property | PropertyDefinitionDomain) {
  return 'propertyDefinitionId' in property
    ? property.propertyDefinitionId
    : property.id;
}

function selectedOptionIds(
  property: Property | PropertyDefinitionDomain
): Set<string> {
  if (!('value' in property)) return new Set();
  if (
    property.valueType !== 'SELECT_STRING' &&
    property.valueType !== 'SELECT_NUMBER'
  ) {
    return new Set();
  }

  return new Set(property.value ?? []);
}

function propertyEditorEntityType(entity: PropertyEditorEntity): EntityType {
  if ('entityType' in entity) return entity.entityType;
  if (isTaskEntity(entity)) return 'TASK';
  return macroEntityToPropertyEntityType(entity);
}

export function PropertyEditorModal() {
  const saveProperties = useSavePropertyForMultiEntitites();
  const handlePropertySave = (value: PropertyApiValues) => {
    const { selectedEntities, targetProperty } = propertyEditorState;
    if (!selectedEntities.length || !targetProperty) return;

    // The value shows on the items once the modal closes.
    fireAndForget(
      saveProperties(selectedEntities, targetProperty, value),
      'property-editor'
    );
  };

  return (
    <PropertyEditorDialog
      isOpen={propertyEditorOpen()}
      state={propertyEditorState}
      onModeChange={setPropertyEditorMode}
      onTargetChange={setPropertyEditorTarget}
      onClose={closePropertyEditor}
      onSave={(_property, value) => handlePropertySave(value)}
      onPropertyAdded={
        propertyEditorOpen() &&
        propertyEditorState.selectedEntities.length === 1 &&
        hasPropertyEditorPropertyAddedHandler()
          ? notifyPropertyEditorPropertyAdded
          : undefined
      }
    />
  );
}

/** Shared property selection, creation and value editing for entities and drafts. */
export function PropertyEditorDialog(props: {
  isOpen: boolean;
  state: PropertyEditorState;
  onModeChange: (mode: PropertyEditorState['mode']) => void;
  onTargetChange: (property: Property | PropertyDefinitionDomain) => void;
  onClose: () => void;
  onSave: (
    property: Property | PropertyDefinitionDomain,
    value: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => void;
  onPropertyAdded?: (ids?: string[]) => void | Promise<void>;
  onPropertyCreated?: (
    property: PropertyDefinitionWithOptions
  ) => void | Promise<void>;
  availableProperties?: PropertyDefinitionDomain[];
  properties?: Property[];
}) {
  const [dialogRef, setDialogRef] = createSignal<HTMLElement | undefined>();
  const [attach, hotkeyScope] = useHotkeyDOMScope('property-editor');
  const [searchValue, setSearchValue] = createSignal('');
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const [cameFromSelector, setCameFromSelector] = createSignal(false);
  const [createPropertyInitialName, setCreatePropertyInitialName] =
    createSignal<string | null>(null);
  const [placeholder, setPlaceholder] = createSignal('');
  let editorRevision = 0;
  let focusScalarControl: (() => void) | undefined;
  onCleanup(() => editorRevision++);

  // An editor belongs to one property on one set of items: reopened on
  // another while it is open, it starts over instead of keeping a highlight
  // the person moved to on the previous one.
  const selectedEntityIds = () =>
    props.state.selectedEntities.map((entity) => entity.id).join(',');
  const valueEditorTarget = () => {
    const property = props.state.targetProperty;
    return `value:${property ? propertyIdentity(property) : ''}:${selectedEntityIds()}`;
  };
  const tagEditorTarget = () => `tags:${selectedEntityIds()}`;

  const handlePropertySave = (
    value: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => {
    const property = props.state.targetProperty;
    if (!property) return;
    props.onSave(property, value, event);
    if (!event?.shiftKey) props.onClose();
  };

  const openCreateProperty = (initialName: string) => {
    setCreatePropertyInitialName(initialName);
  };

  // The property list and the create dialog offer a property only where the
  // server lets it apply (Stage on a company, Parent Task on a task), so they
  // need the entity type when every selected entity shares one. A host with
  // no selection (a draft) supplies it to the create dialog through its
  // properties context.
  const selectedEntityType = () => {
    const [first, ...rest] = props.state.selectedEntities.map(
      propertyEditorEntityType
    );
    return rest.every((type) => type === first) ? first : undefined;
  };

  let searchInput: HTMLInputElement | undefined;
  /**
   * The create dialog takes focus with it when it closes, and the next keys
   * would reach the app's shortcuts. Hand focus back to the search field.
   */
  const closeCreateProperty = () => {
    setCreatePropertyInitialName(null);
    if (!isTouchDevice()) searchInput?.focus();
  };

  const handlePropertyCreated = async (
    _propertyDefinitionId?: string,
    propertyDefinition?: PropertyDefinition
  ) => {
    closeCreateProperty();
    if (!propertyDefinition) return;

    const revision = editorRevision;
    const createdDefinitionId = propertyDefinition.id;
    const shouldNotifySelectedEntity =
      !props.onPropertyCreated && Boolean(props.onPropertyAdded);

    if (shouldNotifySelectedEntity) {
      try {
        await props.onPropertyAdded?.([createdDefinitionId]);
      } catch (error) {
        console.error('Failed to add created property to entity', error);
      }
    }

    let created: PropertyDefinitionWithOptions = {
      definition: propertyDefinition,
      property_options: [],
    };
    try {
      const propertyWithOptions =
        await fetchPropertyDefinitionWithOptions(createdDefinitionId);
      if (propertyWithOptions && 'definition' in propertyWithOptions) {
        created = propertyWithOptions;
      }
    } catch (error) {
      console.error('Failed to fetch created property options', error);
    }

    if (!props.isOpen || revision !== editorRevision) return;
    await props.onPropertyCreated?.(created);
    if (!props.isOpen || revision !== editorRevision) return;
    batch(() => {
      props.onTargetChange(
        toPropertyDefinitionDomain(created.definition, created.property_options)
      );
      props.onModeChange('direct');
      setCameFromSelector(true);
    });
  };

  /** Adds a property to the selection and opens its value. */
  const selectProperty = async (
    property: Property | PropertyDefinitionDomain
  ) => {
    const revision = editorRevision;
    await props.onPropertyAdded?.([propertyIdentity(property)]);
    if (!props.isOpen || revision !== editorRevision) return;
    batch(() => {
      props.onTargetChange(property);
      props.onModeChange('direct');
      setCameFromSelector(true);
    });
  };

  /**
   * Leaves the create dialog for the built-in property it suggested, as if
   * that property had been picked from the list. A host that edits the
   * property with its own control still takes the value through `onSave`.
   */
  const selectBuiltInProperty = async (definitionId: string) => {
    const revision = editorRevision;
    let builtIn: PropertyDefinitionResponse | undefined;
    try {
      builtIn = await fetchPropertyDefinitionWithOptions(definitionId);
    } catch (error) {
      console.error('Failed to fetch the built-in property', error);
    }

    if (!props.isOpen || revision !== editorRevision) return;
    if (!builtIn) {
      toast.failure(ERROR_MESSAGES.PROPERTY_FETCH);
      return;
    }

    closeCreateProperty();
    await selectProperty(
      'definition' in builtIn
        ? toPropertyDefinitionDomain(
            builtIn.definition,
            builtIn.property_options
          )
        : toPropertyDefinitionDomain(builtIn)
    );
  };

  const { dispose: disposeHotkey } = registerHotkey({
    hotkey: ['escape'],
    description: () => t('taskProperties.closeEditor'),
    keyDownHandler: (event) => {
      if (event?.isComposing || event?.keyCode === 229) return false;
      props.onClose();
      return true;
    },
    scopeId: hotkeyScope,
  });
  onCleanup(disposeHotkey);

  const editorMode = createMemo(() => props.state.mode);
  const editorOpen = createMemo(() => props.isOpen);

  createEffect(
    on([editorMode, editorOpen], () => {
      editorRevision++;
      setSelectedIndex(0);
      setSearchValue('');
      setPlaceholder('');
      if (!editorOpen() || editorMode() === 'selector') {
        setCameFromSelector(false);
      }
    })
  );

  const isScalarDirectMode = () =>
    props.state.mode === 'direct' &&
    isScalarPropertyType(props.state.targetProperty?.valueType);

  const goBackToSelector = () => {
    batch(() => {
      setCameFromSelector(false);
      props.onModeChange('selector');
    });
    queueMicrotask(() => {
      if (!isTouchDevice()) searchInput?.focus();
    });
  };

  const handleSearchKeyDown = (event: KeyboardEvent) => {
    if (event.isComposing || event.keyCode === 229) {
      if (event.key === 'Escape') event.stopPropagation();
      return;
    }

    if (
      event.key === 'Backspace' &&
      !event.repeat &&
      !event.metaKey &&
      !event.ctrlKey &&
      !event.altKey &&
      cameFromSelector() &&
      props.state.mode !== 'selector' &&
      event.currentTarget instanceof HTMLInputElement &&
      event.currentTarget.value === ''
    ) {
      event.preventDefault();
      goBackToSelector();
    }
  };

  const keybindings = useListKeyBindings(() => dialogRef());

  return (
    <Dialog
      open={props.isOpen}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      onEscapeKeyDown={(event) => {
        if (event.isComposing || event.keyCode === 229) {
          event.preventDefault();
        }
      }}
      onOpenAutoFocus={(event) => {
        if (isTouchDevice()) return;
        event.preventDefault();
        if (isScalarDirectMode()) {
          focusScalarControl?.();
        } else {
          searchInput?.focus();
        }
      }}
      contentRef={mergeRefs(attach, setDialogRef)}
    >
      <CommandMenuShell depth={2} class="rounded-xl max-h-108 text-sm">
        <Show
          when={!isScalarDirectMode()}
          fallback={
            <Show when={valueEditorTarget()} keyed>
              {(_target) => (
                <PropertyValueEditor
                  property={props.state.targetProperty}
                  searchValue={searchValue}
                  selectedIndex={selectedIndex}
                  setSelectedIndex={setSelectedIndex}
                  setKeybindings={keybindings}
                  setPlaceholder={setPlaceholder}
                  onSave={handlePropertySave}
                  selectedEntities={props.state.selectedEntities}
                  properties={props.properties}
                  onBack={cameFromSelector() ? goBackToSelector : undefined}
                  registerFocus={(focus) => {
                    focusScalarControl = focus;
                  }}
                />
              )}
            </Show>
          }
        >
          <CommandMenuShell.Header>
            <Show when={cameFromSelector() && props.state.mode !== 'selector'}>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={t('taskProperties.backToProperties')}
                tooltip={t('taskProperties.backToProperties')}
                onClick={goBackToSelector}
                class="-ml-2 shrink-0"
              >
                <ArrowLeftIcon class="size-3.5 shrink-0 pointer-events-none" />
              </Button>
            </Show>
            <Switch
              fallback={
                <span class="pl-2 text-ink-extra-muted/55 pointer-events-none">
                  <PropertiesIcon class="size-3" />
                </span>
              }
            >
              <Match
                when={
                  props.state.mode === 'direct' && props.state.targetProperty
                }
              >
                {(targetProperty) => (
                  <span class="shrink-0 pointer-events-none">
                    <PropertyDataTypeIcon
                      property={targetProperty()}
                      class="size-4 text-ink-muted"
                    />
                  </span>
                )}
              </Match>
              <Match when={props.state.mode === 'tag'}>
                <span class="shrink-0 text-ink-muted pointer-events-none">
                  <TagIcon class="size-3.5" />
                </span>
              </Match>
            </Switch>
            <SearchInput
              inputRef={(element) => {
                searchInput = element;
              }}
              placeHolder={placeholder() || t('taskProperties.chooseProperty')}
              value={searchValue}
              setValue={setSearchValue}
              focusedIndex={selectedIndex}
              setFocusedIndex={setSelectedIndex}
              onKeyDown={handleSearchKeyDown}
            />
          </CommandMenuShell.Header>
          <CommandMenuShell.Body>
            <Switch>
              <Match when={props.state.mode === 'selector'}>
                <div class="overflow-scroll scrollbar-hidden">
                  <PropertyList
                    searchTerm={searchValue()}
                    focusedIndex={selectedIndex}
                    setFocusedIndex={setSelectedIndex}
                    setKeybindings={keybindings}
                    onCreateProperty={openCreateProperty}
                    properties={props.availableProperties}
                    existingPropertyIds={[
                      ...(props.properties?.map(
                        (p) => p.propertyDefinitionId
                      ) ?? []),
                      ...(props.state.hiddenDefinitionIds ?? []),
                    ]}
                    forEntityType={selectedEntityType()}
                    onTagSelected={
                      !props.onPropertyAdded &&
                      props.state.selectedEntities.length > 0 &&
                      props.state.selectedEntities.every(canTagEntity)
                        ? () => {
                            batch(() => {
                              props.onModeChange('tag');
                              setCameFromSelector(true);
                            });
                          }
                        : undefined
                    }
                    onPropertySelected={selectProperty}
                  />
                </div>
              </Match>
              <Match when={props.state.mode === 'direct'}>
                <Show when={valueEditorTarget()} keyed>
                  {(_target) => (
                    <PropertyValueEditor
                      property={props.state.targetProperty}
                      searchValue={searchValue}
                      selectedIndex={selectedIndex}
                      setSelectedIndex={setSelectedIndex}
                      setKeybindings={keybindings}
                      setPlaceholder={setPlaceholder}
                      onSave={handlePropertySave}
                      selectedEntities={props.state.selectedEntities}
                      properties={props.properties}
                    />
                  )}
                </Show>
              </Match>
              <Match when={props.state.mode === 'tag'}>
                <Show when={tagEditorTarget()} keyed>
                  {(_target) => (
                    <TagAssignmentEditor
                      entities={props.state.selectedEntities}
                      searchValue={searchValue}
                      selectedIndex={selectedIndex}
                      setSelectedIndex={setSelectedIndex}
                      setKeybindings={keybindings}
                      setPlaceholder={setPlaceholder}
                    />
                  )}
                </Show>
              </Match>
            </Switch>
          </CommandMenuShell.Body>
        </Show>
      </CommandMenuShell>
      <Show when={createPropertyInitialName()}>
        {(initialName) => (
          <CreatePropertyModal
            isOpen
            initialName={initialName()}
            entityType={selectedEntityType()}
            autoPinOnCreate={false}
            onClose={closeCreateProperty}
            onPropertyCreated={handlePropertyCreated}
            onUseBuiltIn={selectBuiltInProperty}
            hiddenBuiltInIds={props.state.hiddenDefinitionIds}
          />
        )}
      </Show>
    </Dialog>
  );
}

function SearchInput(props: {
  inputRef?: (element: HTMLInputElement) => void;
  placeHolder: string;
  setValue: Setter<string>;
  value: Accessor<string>;
  focusedIndex: Accessor<number>;
  setFocusedIndex: Setter<number>;
  onKeyDown?: (e: KeyboardEvent) => void;
}) {
  let inputRef: HTMLInputElement | undefined;

  onMount(() => {
    if (!isTouchDevice()) {
      inputRef?.focus();
    }
  });

  return (
    <CommandMenuSearchInput
      ref={(element: HTMLInputElement) => {
        inputRef = element;
        props.inputRef?.(element);
      }}
      type="text"
      class="text-base"
      placeholder={props.placeHolder}
      value={props.value()}
      onInput={(e) => props.setValue(e.target.value)}
      onKeyDown={(e) => {
        if (props.onKeyDown) {
          props.onKeyDown(e);
        }
      }}
      autofocus={!isTouchDevice()}
    />
  );
}

function PropertyList(props: {
  searchTerm: string;
  focusedIndex: Accessor<number>;
  setFocusedIndex: Setter<number>;
  setKeybindings: (navAction: ListNavActions) => void;
  onCreateProperty: (initialName: string) => void;
  onPropertySelected: (
    property: Property | PropertyDefinitionDomain
  ) => void | Promise<void>;
  onTagSelected?: () => void;
  properties?: PropertyDefinitionDomain[];
  existingPropertyIds?: string[];
  forEntityType?: EntityType;
}) {
  const allProperties = useAllProperties(
    () => !props.properties,
    () => props.forEntityType
  );
  const properties = () => props.properties ?? allProperties();

  const { filteredProperties } = usePropertySelection(
    () => props.existingPropertyIds ?? [],
    properties,
    () => props.searchTerm,
    () => props.properties !== undefined,
    () => props.forEntityType
  );

  const showTagAssignmentOption = createMemo(() => {
    if (!props.onTagSelected) return false;

    const query = props.searchTerm.toLowerCase().trim();
    return !query || 'tags'.includes(query) || 'label'.includes(query);
  });
  const createPropertyName = () => props.searchTerm.trim();
  const exactPropertyMatchExists = () => {
    const name = createPropertyName().toLowerCase();
    if (!name) return false;
    return properties().some(
      (property) =>
        property.displayName.trim().toLowerCase() === name ||
        propertyDisplayName(property).trim().toLowerCase() === name
    );
  };
  const showCreatePropertyOption = () =>
    createPropertyName().length > 0 && !exactPropertyMatchExists();

  const rowCount = () =>
    filteredProperties().length +
    (showTagAssignmentOption() ? 1 : 0) +
    (showCreatePropertyOption() ? 1 : 0);

  type PropertyListRow =
    | { type: 'create'; name: string }
    | { type: 'tags' }
    | { type: 'property'; property: Property | PropertyDefinitionDomain };

  const rows = createMemo(() => {
    const nextRows: PropertyListRow[] = [];

    if (showTagAssignmentOption()) {
      nextRows.push({ type: 'tags' });
    }

    for (const property of filteredProperties()) {
      nextRows.push({ type: 'property', property });
    }

    if (showCreatePropertyOption()) {
      nextRows.push({ type: 'create', name: createPropertyName() });
    }

    return nextRows;
  });

  createEffect(() => {
    props.searchTerm;
    props.setFocusedIndex(0);
  });

  const selectRow = async (row: PropertyListRow) => {
    if (row.type === 'create') {
      props.onCreateProperty(row.name);
      return;
    }

    if (row.type === 'tags') {
      props.onTagSelected?.();
      return;
    }

    await props.onPropertySelected(row.property);
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex: props.focusedIndex,
    setSelectedIndex: props.setFocusedIndex,
    onSelect: selectRow,
  });

  props.setKeybindings({
    select: () => {
      void listController.selectSelected();
    },
    next: () => {
      listController.selectNext();
    },
    previous: () => {
      listController.selectPrevious();
    },
  });

  const rowId = (row: PropertyListRow, index: number) => {
    if (row.type === 'create') return 'property-editor-option-create';
    if (row.type === 'tags') return 'property-editor-option-tags';
    return `property-editor-option-${index}`;
  };

  const propertiesPending = () =>
    !props.properties && allProperties.isPending();

  return (
    <Show
      when={rowCount() > 0}
      fallback={
        <Show
          when={!propertiesPending()}
          fallback={
            <PickerRowsSkeleton label={t('taskProperties.loadingProperties')} />
          }
        >
          <CommandMenuEmptyState>
            {t('taskProperties.noMatchingProperties')}
          </CommandMenuEmptyState>
        </Show>
      }
    >
      <CommandMenuList
        items={rows()}
        selectedIndex={props.focusedIndex()}
        scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
        itemId={rowId}
        onSelect={selectRow}
        onItemMouseMove={(index) =>
          listController.setSelectedIndexFromPointer(index)
        }
      >
        {(row) => (
          <Switch>
            <Match when={row.type === 'create'}>
              <PencilIcon class="size-4 text-ink-muted opacity-50" />
              <div class="flex-1 text-left flex">
                <p class="text-sm font-medium">
                  {t('taskProperties.createPropertyNamed', {
                    name: createPropertyName(),
                  })}
                </p>
              </div>
            </Match>
            <Match when={row.type === 'tags'}>
              <TagIcon class="size-4 text-ink-muted opacity-50" />
              <div class="flex-1 text-left flex">
                <p class="text-sm font-medium">{t('viewMenus.tags')}</p>
              </div>
            </Match>
            <Match when={row.type === 'property' && row.property}>
              {(property) => (
                <>
                  <PropertyDataTypeIcon
                    property={property()}
                    class="opacity-50"
                  />
                  <div class="flex-1 text-left flex">
                    <p class="text-sm font-medium">
                      {propertyDisplayName(property())}
                    </p>
                  </div>
                </>
              )}
            </Match>
          </Switch>
        )}
      </CommandMenuList>
      <Show when={propertiesPending()}>
        <PickerRowsSkeleton
          label={t('taskProperties.loadingProperties')}
          count={3}
        />
      </Show>
    </Show>
  );
}

function TagAssignmentEditor(props: {
  entities: PropertyEditorEntity[];
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  setKeybindings: (binding: ListNavActions) => void;
  setPlaceholder: Setter<string>;
}) {
  const tagsQuery = useTagsQuery();
  const currentTeamQuery = useCurrentTeamQuery();
  // Multi-entity tag edits keep their optimistic state in this editor. The
  // mutation variables still carry each entity id for the API and invalidation.
  const tagAssignmentMutationScope = `property-editor-tags:${props.entities
    .map((entity) => entity.id)
    .sort()
    .join(':')}`;
  const updateTagOptions = useBulkUpdateEntityPropertyOptionsMutation(
    tagAssignmentMutationScope
  );
  const [tagEditorMode, setTagEditorMode] =
    createSignal<TagEditorDialogMode | null>(null);
  const [tagEditorOpen, setTagEditorOpen] = createControlledOpenSignal(false, {
    id: 'property-tag-edit',
  });
  const singleEntityForDocTags =
    props.entities.length === 1 ? props.entities[0] : undefined;
  const singleDocTags = singleEntityForDocTags
    ? useDocTags(
        singleEntityForDocTags.id,
        propertyEditorEntityType(singleEntityForDocTags)
      )
    : undefined;
  const singleDocTagsSource = () =>
    props.entities.length === 1 &&
    props.entities[0]?.id === singleEntityForDocTags?.id
      ? singleDocTags
      : undefined;
  const singleEntityProperties = singleEntityForDocTags
    ? useEntityPropertiesQuery(
        () => propertyEditorEntityType(singleEntityForDocTags),
        () => singleEntityForDocTags.id,
        false
      )
    : undefined;
  // Until the item's properties are read every tag looks unapplied, so a pick
  // could only add: the applied tags would neither show nor be removable.
  // A failed read still allows tagging: its saves are additions and removals
  // the server merges, so nothing unread is lost.
  const waitsForSavedTags = () =>
    Boolean(singleDocTagsSource()) &&
    singleEntityProperties?.data === undefined &&
    !singleEntityProperties?.error;
  const currentEntityTagIds = () => {
    const docTags = singleDocTagsSource();
    if (docTags && singleEntityForDocTags) {
      return docTagIdsByDefinition(singleEntityForDocTags.id, docTags);
    }
    return entityTagIdsByDefinition(props.entities);
  };
  const initialEntityTagIds = currentEntityTagIds();
  const [orderedTagIds, setOrderedTagIds] =
    createSignal<EntityTagIdsByDefinition>(initialEntityTagIds);
  const [localTagIds, setLocalTagIds] =
    createSignal<EntityTagIdsByDefinition>(initialEntityTagIds);
  const [openOrderFrozen, setOpenOrderFrozen] = createSignal(false);
  let syncedEntityIds = props.entities.map((entity) => entity.id).join('\0');

  createEffect(() => {
    props.setPlaceholder(t('taskProperties.changeOrAddTags'));
  });

  createEffect(() => {
    const docTags = singleDocTagsSource();
    if (!docTags || openOrderFrozen()) return;

    const nextTagIds = currentEntityTagIds();
    setOrderedTagIds(nextTagIds);
    setLocalTagIds(nextTagIds);
  });

  createEffect(
    on(
      () => props.entities.map((entity) => entity.id).join('\0'),
      (entityIds) => {
        if (entityIds === syncedEntityIds) return;

        syncedEntityIds = entityIds;
        setOpenOrderFrozen(false);
        const nextTagIds = currentEntityTagIds();
        setOrderedTagIds(nextTagIds);
        setLocalTagIds(nextTagIds);
      }
    )
  );

  const teamName = () =>
    currentTeamQuery.data?.team.name?.trim() || t('taskProperties.ownerTeam');

  const tagItems = createMemo<TagOptionItem[]>(() => {
    const items: TagOptionItem[] = [];
    for (const set of tagsQuery.data ?? []) {
      if (!set.definition) continue;
      const sortedOptions = [...set.options].sort(
        (a, b) => a.displayOrder - b.displayOrder
      );
      for (const option of sortedOptions) {
        items.push({ scope: set.scope, definition: set.definition, option });
      }
    }
    return items;
  });
  const tagDefinitionsById = createMemo(() => {
    const definitions = new Map<string, PropertyDefinitionDetailResponse>();
    for (const item of tagItems()) {
      definitions.set(item.definition.id, item.definition);
    }
    return definitions;
  });

  const isFullyApplied = (item: TagOptionItem) => {
    const docTags = singleDocTagsSource();
    if (docTags) return docTags.isApplied(item.option.id);

    if (props.entities.length === 0) return false;
    return props.entities.every((entity) =>
      getTagIds(localTagIds(), entity.id, item.definition.id).includes(
        item.option.id
      )
    );
  };

  const wasFullyAppliedWhenOpened = (item: TagOptionItem) => {
    if (props.entities.length === 0) return false;
    return props.entities.every((entity) =>
      getTagIds(orderedTagIds(), entity.id, item.definition.id).includes(
        item.option.id
      )
    );
  };

  const filteredItems = createMemo(() => {
    const query = props.searchValue().trim().toLowerCase();
    const matchesQuery = (item: TagOptionItem) =>
      !query || tagOptionLabel(item.option).toLowerCase().includes(query);

    const matchingItems = tagItems().filter(matchesQuery);
    const applied = matchingItems.filter(wasFullyAppliedWhenOpened);
    const remaining = matchingItems.filter(
      (item) => !wasFullyAppliedWhenOpened(item)
    );

    return [...applied, ...remaining];
  });
  const createLabel = () => props.searchValue().trim();
  const exactTagMatchExists = () => {
    const label = createLabel().toLowerCase();
    return (
      !!label &&
      tagItems().some(
        (item) => tagOptionLabel(item.option).toLowerCase() === label
      )
    );
  };
  const showCreateRow = () =>
    createLabel().length > 0 && !exactTagMatchExists();
  const hasSearch = () => createLabel().length > 0;
  const hadAnyAppliedTagsWhenOpened = () => {
    for (const byDefinition of orderedTagIds().values()) {
      for (const optionIds of byDefinition.values()) {
        if (optionIds.length > 0) return true;
      }
    }
    return false;
  };
  const showClearAllRow = () => hadAnyAppliedTagsWhenOpened();
  const showClearAllAtTop = () => showClearAllRow() && !hasSearch();
  const showClearAllAtBottom = () => showClearAllRow() && hasSearch();
  const selectedGroupSize = createMemo(
    () => filteredItems().filter(wasFullyAppliedWhenOpened).length
  );

  type TagAssignmentRow =
    | { type: 'clear'; separatorBefore: boolean }
    | { type: 'tag'; item: TagOptionItem; separatorBefore: boolean }
    | { type: 'create'; separatorBefore: boolean };

  const rows = createMemo(() => {
    const nextRows: TagAssignmentRow[] = [];
    if (waitsForSavedTags()) return nextRows;

    if (showClearAllAtTop()) {
      nextRows.push({ type: 'clear', separatorBefore: false });
    }

    for (const [index, item] of filteredItems().entries()) {
      nextRows.push({
        type: 'tag',
        item,
        separatorBefore: index === selectedGroupSize() && index > 0,
      });
    }

    if (showCreateRow()) {
      nextRows.push({
        type: 'create',
        separatorBefore: filteredItems().length > 0,
      });
    }

    if (showClearAllAtBottom()) {
      nextRows.push({
        type: 'clear',
        separatorBefore: filteredItems().length > 0 || showCreateRow(),
      });
    }

    return nextRows;
  });

  const rowCount = () => rows().length;

  createEffect(() => {
    props.searchValue();
    props.setSelectedIndex(0);
  });
  createEffect(() => {
    const index = props.selectedIndex();
    const elem = document.getElementById(`tag-assignment-option-${index}`);
    elem?.scrollIntoView({ block: 'nearest' });
  });

  const updateLocalOption = (item: TagOptionItem, remove: boolean) => {
    setLocalTagIds((prev) => {
      const next = new Map(prev);
      for (const entity of props.entities) {
        const byDefinition = new Map(next.get(entity.id) ?? []);
        const current = byDefinition.get(item.definition.id) ?? [];
        byDefinition.set(
          item.definition.id,
          remove
            ? current.filter((id) => id !== item.option.id)
            : current.includes(item.option.id)
              ? current
              : [...current, item.option.id]
        );
        next.set(entity.id, byDefinition);
      }
      return next;
    });
  };

  const toggleTag = async (
    item: TagOptionItem,
    event?: KeyboardEvent | MouseEvent
  ) => {
    const remove = isFullyApplied(item);
    const shouldClose = !event?.shiftKey;
    const docTags = singleDocTagsSource();
    setOpenOrderFrozen(true);

    if (docTags) {
      const selectedIds = new Set(
        docTags.appliedTags().map((tag) => tag.optionId)
      );
      if (remove) selectedIds.delete(item.option.id);
      else selectedIds.add(item.option.id);

      const update = docTags.setTagSelection(selectedIds);
      if (shouldClose) closePropertyEditor();

      try {
        await update;
      } catch (error) {
        console.error('Failed to update tags', error);
      }
      return;
    }

    const previousTagIds = localTagIds();
    updateLocalOption(item, remove);

    try {
      const update = Promise.all(
        props.entities.map(async (entity) => {
          const entityType = propertyEditorEntityType(entity);
          const current = getTagIds(
            previousTagIds,
            entity.id,
            item.definition.id
          );
          const hasOption = current.includes(item.option.id);

          if (remove && !hasOption) return;
          if (!remove && hasOption) return;

          const nextOptionIds = remove
            ? current.filter((id) => id !== item.option.id)
            : [...current, item.option.id];

          await updateTagOptions.mutateAsync({
            entityId: entity.id,
            entityType,
            properties: [
              {
                property: tagDefinitionDomain(item.definition),
                currentOptionIds: current,
                nextOptionIds,
              },
            ],
          });
        })
      );

      if (shouldClose) closePropertyEditor();
      await update;
    } catch (error) {
      if (!shouldClose) {
        setLocalTagIds(previousTagIds);
      }
      console.error('Failed to update tags', error);
    }
  };

  const openCreateTag = () => {
    const label = createLabel();
    if (!showCreateRow() || !label) return;

    setTagEditorMode({
      type: 'create',
      initialScope: currentTeamQuery.data?.team ? 'team' : 'user',
      initialLabel: label,
    });
    setTagEditorOpen(true, false);
  };

  const openEditTag = (item: TagOptionItem) => {
    setTagEditorMode({
      type: 'edit',
      tag: {
        scope: item.scope,
        propertyDefinitionId: item.definition.id,
        option: item.option,
      },
    });
    setTagEditorOpen(true, false);
  };

  const clearAllTags = async (event?: KeyboardEvent | MouseEvent) => {
    if (!showClearAllRow()) return;

    const shouldClose = !event?.shiftKey;
    const docTags = singleDocTagsSource();
    setOpenOrderFrozen(true);

    if (docTags) {
      const update = docTags.setTagSelection(new Set());
      if (shouldClose) closePropertyEditor();

      try {
        await update;
      } catch (error) {
        console.error('Failed to clear tags', error);
      }
      return;
    }

    const previousTagIds = localTagIds();
    setLocalTagIds(
      new Map(
        props.entities.map((entity) => [entity.id, new Map<string, string[]>()])
      )
    );

    try {
      const updates: Promise<unknown>[] = [];
      for (const entity of props.entities) {
        const entityType = propertyEditorEntityType(entity);
        const byDefinition = previousTagIds.get(entity.id) ?? new Map();
        const properties = [...byDefinition].flatMap(
          ([definitionId, optionIds]) => {
            if (optionIds.length === 0) return [];
            const definition = tagDefinitionsById().get(definitionId);
            if (!definition) return [];

            return [
              {
                property: tagDefinitionDomain(definition),
                currentOptionIds: optionIds,
                nextOptionIds: [],
              },
            ];
          }
        );

        if (properties.length > 0) {
          updates.push(
            updateTagOptions.mutateAsync({
              entityId: entity.id,
              entityType,
              properties,
            })
          );
        }
      }

      if (shouldClose) closePropertyEditor();
      await Promise.all(updates);
    } catch (error) {
      if (!shouldClose) {
        setLocalTagIds(previousTagIds);
      }
      console.error('Failed to clear tags', error);
    }
  };

  const applyCreatedTag = async (
    scope: TagScope,
    definition: PropertyDefinitionDetailResponse,
    optionId: string
  ) => {
    const docTags = singleDocTagsSource();
    setOpenOrderFrozen(true);

    if (docTags) {
      try {
        await docTags.applyTag(scope, optionId);
        closePropertyEditor();
      } catch (error) {
        console.error('Failed to apply created tag', error);
      }
      return;
    }

    const previousTagIds = localTagIds();
    setLocalTagIds((prev) => {
      const next = new Map(prev);
      for (const entity of props.entities) {
        const byDefinition = new Map(next.get(entity.id) ?? []);
        const current = byDefinition.get(definition.id) ?? [];
        byDefinition.set(
          definition.id,
          current.includes(optionId) ? current : [...current, optionId]
        );
        next.set(entity.id, byDefinition);
      }
      return next;
    });

    try {
      await Promise.all(
        props.entities.map(async (entity) => {
          const entityType = propertyEditorEntityType(entity);
          const current = getTagIds(previousTagIds, entity.id, definition.id);
          if (current.includes(optionId)) return;

          await updateTagOptions.mutateAsync({
            entityId: entity.id,
            entityType,
            properties: [
              {
                property: tagDefinitionDomain(definition),
                currentOptionIds: current,
                nextOptionIds: [...current, optionId],
              },
            ],
          });
        })
      );
      closePropertyEditor();
    } catch (error) {
      setLocalTagIds(previousTagIds);
      console.error('Failed to apply created tag', error);
    }
  };

  const selectRow = (
    row: TagAssignmentRow,
    event?: KeyboardEvent | MouseEvent
  ) => {
    if (row.type === 'clear') {
      fireAndForget(clearAllTags(event), 'property-editor');
      return;
    }

    if (row.type === 'create') {
      openCreateTag();
      return;
    }

    fireAndForget(toggleTag(row.item, event), 'property-editor');
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex: props.selectedIndex,
    setSelectedIndex: props.setSelectedIndex,
  });

  const highlight = createGuardedHighlight({
    rows,
    guarded: () => rows()[0]?.type === 'clear',
    searchValue: props.searchValue,
    selectedIndex: props.selectedIndex,
    listController,
  });

  props.setKeybindings({
    next: highlight.selectNext,
    previous: highlight.selectPrevious,
    select: (event) => {
      const row = rows()[highlight.highlightedIndex()];
      if (row) selectRow(row, event);
    },
  });

  return (
    <Show
      when={!tagsQuery.isLoading && !waitsForSavedTags()}
      fallback={<PickerRowsSkeleton label={t('taskProperties.loadingTags')} />}
    >
      <Show
        when={rowCount() > 0}
        fallback={
          <CommandMenuEmptyState>
            {(tagsQuery.data ?? []).length === 0
              ? t('taskProperties.noTagsAvailable')
              : t('taskProperties.noTagsMatch')}
          </CommandMenuEmptyState>
        }
      >
        <CommandMenuList
          items={rows()}
          selectedIndex={highlight.highlightedIndex()}
          scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
          itemId={(_, index) => `tag-assignment-option-${index}`}
          beforeItem={(row) =>
            row.separatorBefore ? (
              <div class="mx-2 my-1 h-px bg-edge-muted/50" />
            ) : null
          }
          onSelect={(row, _, event) => selectRow(row, event)}
          onItemMouseMove={highlight.selectFromPointer}
        >
          {(row) => (
            <Switch>
              <Match when={row.type === 'clear'}>
                <CircleDashedEmpty class="size-4 text-ink-muted opacity-50" />
                <span class="min-w-0 flex-1 truncate text-ink-muted">
                  {t('taskProperties.clearAllTags')}
                </span>
              </Match>
              <Match when={row.type === 'create'}>
                <TagIcon class="size-4 text-ink-muted opacity-50" />
                <span class="min-w-0 flex-1 truncate">
                  {t('taskProperties.createNewTagNamed', {
                    name: createLabel(),
                  })}
                </span>
              </Match>
              <Match when={row.type === 'tag' && row.item}>
                {(item) => (
                  <>
                    <OptionCheckBox
                      checked={isFullyApplied(item())}
                      multiselect
                    />
                    <TagDot color={item().option.color ?? undefined} />
                    <span class="min-w-0 flex-1 truncate">
                      {tagOptionLabel(item().option)}
                    </span>
                    <Show when={item().scope === 'team'}>
                      <span class="max-w-30 shrink-0 truncate rounded-full border border-ink/5 px-1.5 py-0.5 text-[10px] leading-none text-ink-extra-muted">
                        {teamName()}
                      </span>
                    </Show>
                    <button
                      type="button"
                      aria-label={t('taskProperties.editNamed', {
                        name: tagOptionLabel(item().option),
                      })}
                      class="ml-1 flex size-5 shrink-0 items-center justify-center rounded text-ink-extra-muted opacity-0 outline-none hover:bg-hover hover:text-ink group-hover:opacity-100 focus-visible:opacity-100"
                      onMouseDown={(event) => {
                        event.preventDefault();
                        event.stopPropagation();
                      }}
                      onClick={(event) => {
                        event.preventDefault();
                        event.stopPropagation();
                        openEditTag(item());
                      }}
                    >
                      <PencilIcon class="size-3.5" />
                    </button>
                  </>
                )}
              </Match>
            </Switch>
          )}
        </CommandMenuList>
      </Show>
      <TagEditorDialog
        open={tagEditorOpen()}
        mode={tagEditorMode()}
        teamAvailable={Boolean(currentTeamQuery.data?.team)}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          queueMicrotask(() => {
            const selectedRow = document.getElementById(
              `tag-assignment-option-${props.selectedIndex()}`
            );
            if (selectedRow instanceof HTMLElement) {
              selectedRow.focus();
            }
          });
        }}
        onCreateSuccess={async (result) => {
          const definition = result.tagSet.definition;
          if (!definition) return;
          await applyCreatedTag(
            result.tagSet.scope,
            definition,
            result.option.id
          );
        }}
        onClose={() => {
          setTagEditorOpen(false, false);
          setTagEditorMode(null);
        }}
      />
    </Show>
  );
}

function PropertyValueEditor(props: {
  property?: Property | PropertyDefinitionDomain;
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  setKeybindings: (binding: ListNavActions | undefined) => void;
  setPlaceholder: Setter<string>;
  onSave: (
    apiValues: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => void;
  selectedEntities: PropertyEditorEntity[];
  properties?: Property[];
  onBack?: () => void;
  registerFocus?: (focus: (() => void) | undefined) => void;
}) {
  const propertyType = () => props.property?.valueType;
  const singleEntity = () =>
    props.selectedEntities.length === 1 ? props.selectedEntities[0] : null;

  const entityPropertiesQuery = useEntityPropertiesQuery(
    () => {
      const entity = singleEntity();
      return entity ? propertyEditorEntityType(entity) : 'DOCUMENT';
    },
    () => singleEntity()?.id ?? '',
    false
  );

  const resolvedProperty = createMemo(() => {
    const property = props.property;
    if (!property) return undefined;
    if ('value' in property) return property;

    const properties = props.properties ?? entityPropertiesQuery.data ?? [];
    const saved = properties.find(
      (entityProperty) => entityProperty.propertyDefinitionId === property.id
    );
    if (!saved) return property;

    // An item's own copy of a custom property carries no options.
    return { ...saved, options: saved.options ?? property.options };
  });

  // A definition says nothing about the value a saved item already holds, so
  // until the item's properties are read its values are unknown, not empty.
  const savedValueState = (): SavedValueState => {
    const property = resolvedProperty();
    if (props.properties || !singleEntity()) return 'known';
    if (property && 'value' in property) return 'known';
    // A refused project read answers with an empty list and an error.
    if (entityPropertiesQuery.error) return 'failed';
    return entityPropertiesQuery.data === undefined ? 'loading' : 'known';
  };

  const scalarInputTarget = createMemo(() => {
    const property = resolvedProperty();
    if (!property) return undefined;
    if (property.valueType !== 'STRING' && property.valueType !== 'NUMBER') {
      return undefined;
    }
    return { property, valueType: property.valueType };
  });

  const handleSubmit = (
    value: string | number | boolean | Date | EntityReference
  ) => {
    const type = propertyType();
    if (!type || type === 'TAG') return;
    let apiValues = toPropertyApiValue({ valueType: type }, value);
    if (!apiValues) return;
    props.onSave(apiValues);
  };

  return (
    <Switch>
      <Match
        when={
          propertyType() === 'SELECT_STRING' ||
          propertyType() === 'SELECT_NUMBER'
        }
      >
        <SelectPropertyEditor
          property={resolvedProperty()!}
          searchValue={props.searchValue}
          selectedIndex={props.selectedIndex}
          setSelectedIndex={props.setSelectedIndex}
          onSubmit={handleSubmit}
          setKeybindings={props.setKeybindings}
          setPlaceholder={props.setPlaceholder}
          selectedEntityCount={
            props.properties ? 1 : props.selectedEntities.length
          }
          onSave={props.onSave}
          savedValueState={savedValueState()}
        />
      </Match>
      <Match when={propertyType() === 'ENTITY'}>
        <EntityPropertyEditor
          property={resolvedProperty()}
          outsideTeamEntity={(() => {
            const entity = singleEntity();
            if (!entity) return undefined;
            return outsideTeamEntity({
              entityType: propertyEditorEntityType(entity),
              blockId: entity.id,
            });
          })()}
          searchValue={props.searchValue}
          selectedIndex={props.selectedIndex}
          setSelectedIndex={props.setSelectedIndex}
          onSubmit={handleSubmit}
          setKeybindings={props.setKeybindings}
          setPlaceholder={props.setPlaceholder}
          selectedEntityCount={
            props.properties ? 1 : props.selectedEntities.length
          }
          onSave={props.onSave}
          savedValueState={savedValueState()}
        />
      </Match>
      <Match when={scalarInputTarget()}>
        {(target) => (
          <ScalarPropertyEditor
            property={target().property}
            valueType={target().valueType}
            selectedEntityCount={
              props.properties ? 1 : props.selectedEntities.length
            }
            onSave={props.onSave}
            setKeybindings={props.setKeybindings}
            onBack={props.onBack}
            registerFocus={props.registerFocus}
          />
        )}
      </Match>
      <Match when={propertyType() === 'BOOLEAN' && resolvedProperty()}>
        {(property) => (
          <BooleanPropertyEditor
            property={property()}
            selectedEntityCount={
              props.properties ? 1 : props.selectedEntities.length
            }
            onSave={props.onSave}
            setKeybindings={props.setKeybindings}
            onBack={props.onBack}
            registerFocus={props.registerFocus}
          />
        )}
      </Match>
      <Match when={propertyType() === 'DATE' && resolvedProperty()}>
        {(property) => (
          <DatePropertyEditor
            property={property()}
            searchValue={props.searchValue}
            selectedIndex={props.selectedIndex}
            setSelectedIndex={props.setSelectedIndex}
            onSubmit={(date) => handleSubmit(date)}
            setKeybindings={props.setKeybindings}
            setPlaceholder={props.setPlaceholder}
          />
        )}
      </Match>
      <Match when={propertyType() === 'LINK' && resolvedProperty()}>
        {(property) => (
          <LinkPropertyEditor
            property={property()}
            searchValue={props.searchValue}
            selectedIndex={props.selectedIndex}
            setSelectedIndex={props.setSelectedIndex}
            onSave={props.onSave}
            setKeybindings={props.setKeybindings}
            setPlaceholder={props.setPlaceholder}
            selectedEntityCount={
              props.properties ? 1 : props.selectedEntities.length
            }
            savedValueState={savedValueState()}
          />
        )}
      </Match>
    </Switch>
  );
}

function SelectPropertyEditor(props: {
  property: Property | PropertyDefinitionDomain;
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  onSubmit: (value: string) => void;
  onSave: (
    apiValues: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => void;
  setKeybindings: (binding: ListNavActions) => void;
  setPlaceholder: Setter<string>;
  selectedEntityCount: number;
  savedValueState: SavedValueState;
}) {
  const [localSelectedIds, setLocalSelectedIds] = createSignal(
    selectedOptionIds(props.property)
  );
  const [orderedSelectedIds, setOrderedSelectedIds] = createSignal(
    selectedOptionIds(props.property)
  );
  let syncedPropertyId = propertyIdentity(props.property);
  let syncedSelectionKey = [...selectedOptionIds(props.property)]
    .sort()
    .join('\0');
  const [openOrderFrozen, setOpenOrderFrozen] = createSignal(false);

  createEffect(() => {
    if (props.property.isMultiSelect) {
      props.setPlaceholder(
        t('taskProperties.addValuePlaceholder', {
          property: propertyNameInSentence(props.property),
        })
      );
      return;
    }
    props.setPlaceholder(
      t('taskProperties.setValuePlaceholder', {
        property: propertyNameInSentence(props.property),
      })
    );
  });

  createEffect(() => {
    const propertyId = propertyIdentity(props.property);
    const nextSelectedIds = selectedOptionIds(props.property);
    const nextSelectionKey = [...nextSelectedIds].sort().join('\0');

    if (propertyId !== syncedPropertyId) {
      syncedPropertyId = propertyId;
      syncedSelectionKey = nextSelectionKey;
      setOpenOrderFrozen(false);
      setLocalSelectedIds(nextSelectedIds);
      setOrderedSelectedIds(nextSelectedIds);
      return;
    }

    if (openOrderFrozen() || nextSelectionKey === syncedSelectionKey) return;

    syncedSelectionKey = nextSelectionKey;
    setLocalSelectedIds(nextSelectedIds);
    setOrderedSelectedIds(nextSelectedIds);
  });

  const canGroupMultiValues = () =>
    props.property.isMultiSelect &&
    props.selectedEntityCount === 1 &&
    'value' in props.property;

  // Adding to options that haven't been read would save only the new one and
  // drop the rest; a single option is replaced either way.
  const waitsForSavedValue = () =>
    props.property.isMultiSelect && props.savedValueState !== 'known';

  const filteredOptions = createMemo(() => {
    const options = props.property?.options || [];
    const search = props.searchValue().trim();
    if (!search) return options;
    return fuzzyFilter(search, options, (opt) => String(opt.value.value));
  });

  const orderedOptions = createMemo(() => {
    if (!canGroupMultiValues()) return filteredOptions();

    const selectedAtOpen = orderedSelectedIds();
    const selected = filteredOptions().filter((option) =>
      selectedAtOpen.has(option.id)
    );
    const remaining = filteredOptions().filter(
      (option) => !selectedAtOpen.has(option.id)
    );

    return [...selected, ...remaining];
  });

  const selectedGroupSize = createMemo(() =>
    canGroupMultiValues()
      ? orderedOptions().filter((option) => orderedSelectedIds().has(option.id))
          .length
      : 0
  );

  const searchQuery = () => props.searchValue().trim();
  const showClearAllRow = () =>
    canGroupMultiValues() && orderedSelectedIds().size > 0;
  const showClearAllAtTop = () => showClearAllRow() && !searchQuery();
  const showClearAllAtBottom = () => showClearAllRow() && !!searchQuery();

  type SelectPropertyRow =
    | { type: 'clear'; separatorBefore: boolean }
    | {
        type: 'option';
        option: NonNullable<
          (Property | PropertyDefinitionDomain)['options']
        >[number];
        separatorBefore: boolean;
      };

  const rows = createMemo(() => {
    const nextRows: SelectPropertyRow[] = [];
    if (waitsForSavedValue()) return nextRows;

    if (showClearAllAtTop()) {
      nextRows.push({ type: 'clear', separatorBefore: false });
    }

    for (const [index, option] of orderedOptions().entries()) {
      nextRows.push({
        type: 'option',
        option,
        separatorBefore:
          canGroupMultiValues() && index === selectedGroupSize() && index > 0,
      });
    }

    if (showClearAllAtBottom()) {
      nextRows.push({
        type: 'clear',
        separatorBefore: orderedOptions().length > 0,
      });
    }

    return nextRows;
  });

  const shouldShowHotkeys = createMemo(() => {
    return !props.searchValue().trim() && rows().length <= 9;
  });

  const buildApiValue = (
    selectedIds: Set<string>
  ): PropertyApiValues | null => {
    if (
      props.property.valueType !== 'SELECT_STRING' &&
      props.property.valueType !== 'SELECT_NUMBER'
    ) {
      return null;
    }

    return {
      valueType: props.property.valueType,
      values: selectedIds.size > 0 ? [...selectedIds] : null,
    };
  };

  const toggleOption = (
    optionId: string,
    event?: KeyboardEvent | MouseEvent
  ) => {
    if (!canGroupMultiValues()) {
      props.onSubmit(optionId);
      return;
    }

    const nextSelectedIds = new Set(localSelectedIds());
    setOpenOrderFrozen(true);
    if (nextSelectedIds.has(optionId)) {
      nextSelectedIds.delete(optionId);
    } else {
      nextSelectedIds.add(optionId);
    }

    setLocalSelectedIds(nextSelectedIds);
    const apiValue = buildApiValue(nextSelectedIds);
    if (apiValue) props.onSave(apiValue, event);
  };

  const clearAllOptions = (event?: KeyboardEvent | MouseEvent) => {
    if (!showClearAllRow()) return;

    const nextSelectedIds = new Set<string>();
    setOpenOrderFrozen(true);
    setLocalSelectedIds(nextSelectedIds);
    const apiValue = buildApiValue(nextSelectedIds);
    if (apiValue) props.onSave(apiValue, event);
  };

  const selectRow = (
    row: SelectPropertyRow,
    event?: KeyboardEvent | MouseEvent
  ) => {
    if (row.type === 'clear') {
      clearAllOptions(event);
      return;
    }

    toggleOption(row.option.id, event);
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex: props.selectedIndex,
    setSelectedIndex: props.setSelectedIndex,
  });
  const highlight = createGuardedHighlight({
    rows,
    guarded: () => rows()[0]?.type === 'clear',
    searchValue: props.searchValue,
    selectedIndex: props.selectedIndex,
    listController,
  });

  props.setKeybindings({
    select: (event) => {
      const row = rows()[highlight.highlightedIndex()];
      if (row) selectRow(row, event);
    },
    next: highlight.selectNext,
    previous: highlight.selectPrevious,
  });

  return (
    <Show
      when={rows().length > 0}
      fallback={
        <Show
          when={waitsForSavedValue()}
          fallback={
            <CommandMenuEmptyState>
              {t('taskProperties.noMatchingOptions')}
            </CommandMenuEmptyState>
          }
        >
          <SavedValueStatus
            state={props.savedValueState}
            valuesLabel={propertyNameInSentence(props.property)}
          />
        </Show>
      }
    >
      <CommandMenuList
        items={rows()}
        selectedIndex={highlight.highlightedIndex()}
        scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
        itemId={(_, index) => `property-value-option-${index}`}
        beforeItem={(row) =>
          row.separatorBefore ? (
            <div class="mx-2 my-1 h-px bg-edge-muted/50" />
          ) : null
        }
        onSelect={(row, _, event) => selectRow(row, event)}
        onItemMouseMove={highlight.selectFromPointer}
      >
        {(row, index) => (
          <Switch>
            <Match when={row.type === 'clear'}>
              <CircleDashedEmpty class="size-4 text-ink-muted opacity-50" />
              <span class="min-w-0 flex-1 truncate text-ink-muted">
                {t('taskProperties.clearAll', {
                  property: propertyNameInSentence(props.property),
                })}
              </span>
            </Match>
            <Match when={row.type === 'option' && row.option}>
              {(option) => (
                <>
                  <Show
                    when={canGroupMultiValues()}
                    fallback={<PropertyValueIcon optionId={option().id} />}
                  >
                    <OptionCheckBox
                      checked={localSelectedIds().has(option().id)}
                      multiselect
                    />
                    <PropertyValueIcon optionId={option().id} />
                  </Show>
                  <div class="flex-1 text-left">
                    <p class="text-sm font-medium">
                      {String(option().value.value)}
                    </p>
                  </div>
                  <Show when={shouldShowHotkeys() && index() < 9}>
                    <div class="text-xxs px-1.5 py-0.5 border border-edge-muted text-ink-muted font-mono rounded-xs">
                      <Hotkey shortcut={`${index() + 1}`} />
                    </div>
                  </Show>
                </>
              )}
            </Match>
          </Switch>
        )}
      </CommandMenuList>
    </Show>
  );
}

function DatePropertyEditor(props: {
  property: Property | PropertyDefinitionDomain;
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  onSubmit: (value: Date) => void;
  setKeybindings: (binding: ListNavActions) => void;
  setPlaceholder: Setter<string>;
}) {
  createEffect(() => {
    props.setPlaceholder(
      t('taskProperties.setValuePlaceholder', {
        property: propertyNameInSentence(props.property),
      })
    );
  });

  const dateOptions = useDateSearch({
    query: props.searchValue,
  });

  createEffect(
    on(dateOptions, (options) => {
      if (options.length === 0) {
        props.setSelectedIndex(0);
      } else {
        props.setSelectedIndex(
          Math.min(props.selectedIndex(), options.length - 1)
        );
      }
    })
  );

  const listController = createCommandListController({
    items: dateOptions,
    selectedIndex: props.selectedIndex,
    setSelectedIndex: props.setSelectedIndex,
    onSelect: (option) => props.onSubmit(option.date),
  });

  props.setKeybindings({
    select: () => {
      listController.selectSelected();
    },
    next: () => {
      listController.selectNext();
    },
    previous: () => {
      listController.selectPrevious();
    },
  });

  return (
    <Show
      when={dateOptions().length > 0}
      fallback={
        <Show
          when={props.searchValue().trim()}
          fallback={
            <CommandMenuEmptyState>
              {t('taskProperties.enterDateOrDuration')}
            </CommandMenuEmptyState>
          }
        >
          <CommandMenuEmptyState>
            {t('taskDates.noDatesMatch', { query: props.searchValue() })}
          </CommandMenuEmptyState>
        </Show>
      }
    >
      <CommandMenuList
        items={dateOptions()}
        selectedIndex={props.selectedIndex()}
        scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
        itemId={(_, index) => `date-option-${index}`}
        onSelect={(option) => props.onSubmit(option.date)}
        onItemMouseMove={(index) =>
          listController.setSelectedIndexFromPointer(index)
        }
      >
        {(option) => (
          <>
            <div class="flex-1 text-left">
              <p class="text-sm font-medium">{option.displayText}</p>
            </div>
            <span class="text-xs text-ink-muted">{option.secondaryText}</span>
          </>
        )}
      </CommandMenuList>
    </Show>
  );
}
