import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  type Accessor,
  createContext,
  createEffect,
  createSignal,
  on,
  onCleanup,
  type ParentProps,
  useContext,
} from 'solid-js';
import {
  createValueEditorRequests,
  ValueEditorRequestContext,
} from '../core/value-editor-request';
import { openPropertyEditor } from '../editor/state/propertyEditor';
import type { Property, PropertyApiValues } from '../types';

interface DatePickerModalState {
  property: Property & { valueType: 'DATE' };
  anchor?: HTMLElement;
}

interface CreatePropertyModalState {
  isOpen: boolean;
  autoPinOnCreate?: boolean;
  initialName?: string;
}

export interface PropertySaveHandler {
  saveProperty: (property: Property, value: PropertyApiValues) => Promise<void>;
  saveDate: (property: Property, date: Date) => Promise<void>;
}

interface PropertiesContextValue {
  /** The entity the properties belong to; a composer has none yet. */
  entityId?: string;
  entityType: EntityType;
  canEdit: boolean;
  documentName?: string;
  properties: () => Property[];
  onRefresh: () => void;
  onPropertyAdded: (addedDefinitionIds?: string[]) => void;
  onPropertyAddFailed?: (definitionId: string) => void;
  onPropertyDeleted: () => void;
  onPropertyPinned?: (propertyId: string) => void;
  onPropertyUnpinned?: (
    propertyId: string,
    propertyDefinitionId?: string
  ) => void;
  pinnedPropertyIds?: () => string[];
  addProperty?: (propertyDefinitionId: string) => Promise<void>;
  removeProperty?: (propertyId: string) => Promise<void>;
  saveHandler: PropertySaveHandler;
  /** Previously assigned user IDs retained for re-adding within this record. */
  retainedAssigneeIds: Accessor<readonly string[]>;
  retainAssignees: (ids: readonly string[]) => void;

  // Specific modal state accessors
  datePickerModal: Accessor<DatePickerModalState | null>;
  createPropertyModal: Accessor<CreatePropertyModalState | null>;

  /** Definitions Add property doesn't offer, as the panel shows their rows. */
  selectorHiddenDefinitionIds: () => string[];
  /**
   * Adds definitions to the entity, or pins ones it already has. With
   * `openValueEditor`, the first one's chip opens its value editor once shown.
   */
  addDefinitions: (
    definitionIds: string[],
    options?: { openValueEditor?: boolean }
  ) => void;

  // Specific modal actions
  openPropertySelector: () => void;

  openDatePicker: (
    property: Property & { valueType: 'DATE' },
    anchor?: HTMLElement
  ) => void;
  closeDatePicker: () => void;

  openCreateProperty: (autoPinOnCreate?: boolean, initialName?: string) => void;
  closeCreateProperty: () => void;

  // Convenience function to close all modals
  closeAllModals: () => void;
}

interface PropertiesProviderProps extends ParentProps {
  entityId?: string;
  entityType: EntityType;
  canEdit: boolean;
  documentName?: string;
  properties: () => Property[];
  onRefresh: () => void;
  onPropertyAdded: (addedDefinitionIds?: string[]) => void;
  onPropertyAddFailed?: (definitionId: string) => void;
  onPropertyDeleted: () => void;
  onPropertyPinned?: (propertyId: string) => void;
  onPropertyUnpinned?: (
    propertyId: string,
    propertyDefinitionId?: string
  ) => void;
  pinnedPropertyIds?: () => string[];
  addProperty?: (propertyDefinitionId: string) => Promise<void>;
  removeProperty?: (propertyId: string) => Promise<void>;
  saveHandler: PropertySaveHandler;
  /** Definitions Add property doesn't offer, as the panel shows their rows. */
  selectorHiddenDefinitionIds?: () => string[];
}

const PropertiesContext = createContext<PropertiesContextValue>();

export function PropertiesProvider(props: PropertiesProviderProps) {
  // Modal state signals
  const [datePickerModal, setDatePickerModal] =
    createSignal<DatePickerModalState | null>(null);
  const [createPropertyModal, setCreatePropertyModal] =
    createSignal<CreatePropertyModalState | null>(null);
  const [retainedAssigneeIds, setRetainedAssigneeIds] = createSignal<
    readonly string[]
  >([]);
  const valueEditorRequests = createValueEditorRequests();
  createEffect(
    on(
      () => props.entityId,
      () => {
        setRetainedAssigneeIds([]);
        valueEditorRequests.cancel();
      },
      { defer: true }
    )
  );
  const retainAssignees = (ids: readonly string[]) => {
    setRetainedAssigneeIds((current) => [...new Set([...current, ...ids])]);
  };

  const addPropertyInBackground = async (definitionId: string) => {
    try {
      await props.addProperty?.(definitionId);
      props.onPropertyAdded([definitionId]);
    } catch (error) {
      if (valueEditorRequests.pending() === definitionId) {
        valueEditorRequests.cancel();
      }
      props.onPropertyAddFailed?.(definitionId);
      console.error('Failed to add property to entity', error);
    }
  };

  const addDefinitions = (
    definitionIds: string[],
    options?: { openValueEditor?: boolean }
  ) => {
    if (!definitionIds.length) {
      props.onPropertyAdded();
      return;
    }

    for (const definitionId of definitionIds) {
      const existingProperty = props
        .properties()
        .find((property) => property.propertyDefinitionId === definitionId);

      if (existingProperty) {
        props.onPropertyPinned?.(existingProperty.propertyId);
        continue;
      }

      props.onPropertyAdded([definitionId]);
      // The editor opens the value field without waiting for the add; a
      // value saved meanwhile is held until the add is answered.
      fireAndForget(addPropertyInBackground(definitionId), 'properties');
    }

    const first = definitionIds[0];
    if (options?.openValueEditor && first) valueEditorRequests.request(first);
  };

  // Property Selector actions
  const openPropertySelector = () => {
    if (!props.canEdit) return;
    if (!props.entityId) return;
    openPropertyEditor(
      [
        {
          id: props.entityId,
          name: props.documentName ?? 'Entity',
          entityType: props.entityType,
        },
      ],
      'selector',
      undefined,
      {
        hiddenDefinitionIds: props.selectorHiddenDefinitionIds?.(),
        onPropertyAdded: (definitionIds) => addDefinitions(definitionIds ?? []),
      }
    );
  };

  // Date Picker actions
  const openDatePicker = (
    property: Property & { valueType: 'DATE' },
    anchor?: HTMLElement
  ) => {
    setDatePickerModal({ property, anchor });
  };

  const closeDatePicker = () => {
    setDatePickerModal(null);
  };

  // Create Property actions
  const openCreateProperty = (
    autoPinOnCreate?: boolean,
    initialName?: string
  ) => {
    setCreatePropertyModal({ isOpen: true, autoPinOnCreate, initialName });
  };

  const closeCreateProperty = () => {
    setCreatePropertyModal(null);
  };

  // Convenience function to close all modals
  const closeAllModals = () => {
    setDatePickerModal(null);
    setCreatePropertyModal(null);
  };

  // Handle ESC key to close modals
  // Use capture phase listener to intercept before hotkey system's capture phase handlers
  createEffect(() => {
    const isAnyModalOpen =
      datePickerModal() !== null || createPropertyModal() !== null;

    let handleKeyDown: (e: KeyboardEvent) => void;

    if (isAnyModalOpen) {
      handleKeyDown = (e: KeyboardEvent) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
          closeAllModals();
        }
      };

      document.addEventListener('keydown', handleKeyDown, { capture: true });
    }
    onCleanup(() => {
      document.removeEventListener('keydown', handleKeyDown, {
        capture: true,
      });
    });
  });

  const value: PropertiesContextValue = {
    get entityId() {
      return props.entityId;
    },
    get entityType() {
      return props.entityType;
    },
    get canEdit() {
      return props.canEdit;
    },
    get documentName() {
      return props.documentName;
    },
    properties: props.properties,
    onRefresh: props.onRefresh,
    onPropertyAdded: props.onPropertyAdded,
    onPropertyAddFailed: props.onPropertyAddFailed,
    onPropertyDeleted: props.onPropertyDeleted,
    onPropertyPinned: props.onPropertyPinned,
    onPropertyUnpinned: props.onPropertyUnpinned,
    pinnedPropertyIds: props.pinnedPropertyIds,
    addProperty: props.addProperty,
    removeProperty: props.removeProperty,
    saveHandler: props.saveHandler,
    retainedAssigneeIds,
    retainAssignees,
    // Specific modal state
    datePickerModal,
    createPropertyModal,
    selectorHiddenDefinitionIds: () =>
      props.selectorHiddenDefinitionIds?.() ?? [],
    addDefinitions,
    // Specific modal actions
    openPropertySelector,
    openDatePicker,
    closeDatePicker,
    openCreateProperty,
    closeCreateProperty,
    closeAllModals,
  };

  return (
    <PropertiesContext.Provider value={value}>
      <ValueEditorRequestContext.Provider value={valueEditorRequests}>
        {props.children}
      </ValueEditorRequestContext.Provider>
    </PropertiesContext.Provider>
  );
}

export function usePropertiesContext() {
  const context = useContext(PropertiesContext);
  if (!context) {
    throw new Error(
      'usePropertiesContext must be used within PropertiesProvider'
    );
  }
  return context;
}

export function useMaybePropertiesContext() {
  return useContext(PropertiesContext);
}
