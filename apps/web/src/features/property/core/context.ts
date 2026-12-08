import { type Accessor, createContext, useContext } from 'solid-js';
import type { Property, PropertyApiValues } from '../types';

export type PropertySaveFn = (
  property: Property,
  value: PropertyApiValues
) => Promise<void>;

/**
 * Saves a pick. An entity editor also passes the names its picker showed, by
 * entity ID, so the pick can be named before the entity's own read loads.
 */
export type PropertyPickFn = (
  property: Property,
  value: PropertyApiValues,
  entityNames?: ReadonlyMap<string, string>
) => Promise<void>;

/**
 * A part of a picker an editor can open at: the Assignees menu's Agents
 * section, or that menu listing agents alone.
 */
export type PropertyEditorSection = 'agents' | 'agents-only';

export type PropertyEditFn = (property: Property, anchor?: HTMLElement) => void;

export interface PropertyRootContextValue {
  /** The property as shown: a pick still saving replaces the source value. */
  property: () => Property;
  /** The name the picker showed for an entity in the pick being shown. */
  pickedEntityName: (entityId: string) => string | undefined;
  canEdit: () => boolean;
  /** Saves through the consumer's handler and shows the pick until then. */
  onSave?: PropertyPickFn;
  onEdit?: PropertyEditFn;

  // Local editor open state. Populated by EditTrigger when the consumer hasn't
  // supplied an external onEdit; consumed by PopoverEditor. The anchor passed
  // to openEditor is recorded internally by <Property.Root> and used by the
  // Kobalte popper via getAnchorRect — callers don't read it back.
  editorOpen: Accessor<boolean>;
  /**
   * Opens the editor; `section` names the part of the picker to start at
   * (the Assignees menu's `agents`).
   */
  openEditor: (anchor?: HTMLElement, section?: PropertyEditorSection) => void;
  /** The section the open editor was asked to start at. */
  editorSection: Accessor<PropertyEditorSection | undefined>;
  closeEditor: () => void;
  /**
   * Returns focus to what the editor opened from, as closing it does, for a
   * dialog the closed editor handed off to.
   */
  restoreFocus: () => void;
}

export const PropertyRootContext = createContext<PropertyRootContextValue>();

export function useProperty(): PropertyRootContextValue {
  const ctx = useContext(PropertyRootContext);
  if (!ctx) {
    throw new Error('useProperty must be used within <Property.Root>');
  }
  return ctx;
}
