import { useHoldParentHoverCardOpen } from '@core/component/HoverCard';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { cn, Dropdown } from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  onCleanup,
  splitProps,
  untrack,
} from 'solid-js';
import type { Property, PropertyApiValues } from '../types';
import { copyEntityReferences } from '../utils/copy-entity-references';
import { withApiValues } from '../utils/transforms';
import {
  type PropertyEditFn,
  type PropertyEditorSection,
  type PropertyPickFn,
  PropertyRootContext,
  type PropertyRootContextValue,
  type PropertySaveFn,
} from './context';
import { useValueEditorRequests } from './value-editor-request';

interface PropertyRootProps
  extends Omit<
    JSX.HTMLAttributes<HTMLDivElement>,
    'onSave' | 'property' | 'children'
  > {
  property: Property;
  canEdit?: boolean;
  onSave?: PropertySaveFn;
  onEdit?: PropertyEditFn;
  /** A function receives the property as shown, including a pick still saving. */
  children?: JSX.Element | PropertyRenderProp;
}

type PropertyRenderProp = (property: Accessor<Property>) => JSX.Element;

/**
 * A render prop takes the property. A child component that returns `<Show>`
 * or `<Switch>` also reads as a function, but one without parameters, and
 * must reach the DOM as it is to stay reactive.
 */
function isRenderProp(
  content: JSX.Element | PropertyRenderProp
): content is PropertyRenderProp {
  return typeof content === 'function' && content.length > 0;
}

/**
 * A pick the source has not shown yet. `base` is unset while the save runs;
 * after it succeeds, the pick stays until the source emits a newer property.
 * The definition ID survives a new property's ID assignment mid-save, but not
 * a Root that is reused for another property.
 */
type PendingValue = {
  value: PropertyApiValues;
  propertyDefinitionId: string;
  base?: Property;
  /** `base`'s value when the save succeeded; a store source changes in place. */
  baseValue?: string;
};

/**
 * The names the last pick's picker showed, by entity ID. They outlive the
 * pending value: a chip's own read can answer after the source shows the pick,
 * and chips use these names only while that read loads.
 */
type PickedNames = {
  names: ReadonlyMap<string, string>;
  propertyDefinitionId: string;
};

export function Root(props: PropertyRootProps) {
  const [local, rest] = splitProps(props, [
    'property',
    'canEdit',
    'onSave',
    'onEdit',
    'class',
    'children',
  ]);

  const [editorOpen, setEditorOpen] = createSignal(false);
  const [editorAnchor, setEditorAnchor] = createSignal<HTMLElement | undefined>(
    undefined
  );
  const [editorSection, setEditorSection] =
    createSignal<PropertyEditorSection>();

  useHoldParentHoverCardOpen(editorOpen);

  // Editors close before their save finishes, and the source only catches up
  // once the cache projects the write, so show the pick until then.
  const [pending, setPending] = createSignal<PendingValue>();
  const property = createMemo(() => {
    const current = pending();
    return current &&
      current.propertyDefinitionId === local.property.propertyDefinitionId &&
      (current.base === undefined ||
        (current.base === local.property &&
          current.baseValue === JSON.stringify(local.property.value)))
      ? withApiValues(local.property, current.value)
      : local.property;
  });
  const [picked, setPicked] = createSignal<PickedNames>();
  // Editors read this in event handlers and after awaits, outside any owner.
  // Read there, a caller's conditional prop (`canEdit={a && b}`) compiles to a
  // memo nothing disposes: it outlives this Root, re-runs on its sources, and
  // reads accessors its card's <Show> has already let go of. Reading the prop
  // only here keeps that memo under this Root.
  const canEdit = createMemo(() => local.canEdit ?? false);

  const save: PropertyPickFn = async (saved, pick, entityNames) => {
    const onSave = local.onSave;
    if (!onSave) return;
    // The pick is shown until the source catches up, across the source's own
    // updates, so it can't keep references that belong to the source.
    const value: PropertyApiValues =
      pick.valueType === 'ENTITY' && pick.refs
        ? { ...pick, refs: copyEntityReferences(pick.refs) }
        : pick;
    const entry: PendingValue = {
      value,
      propertyDefinitionId: saved.propertyDefinitionId,
    };
    setPending(entry);
    setPicked(
      entityNames && {
        names: entityNames,
        propertyDefinitionId: saved.propertyDefinitionId,
      }
    );
    try {
      await onSave(saved, value);
      if (pending() === entry) {
        setPending({
          ...entry,
          base: local.property,
          baseValue: JSON.stringify(local.property.value),
        });
      }
    } catch (error) {
      if (pending() === entry) {
        setPending(undefined);
        setPicked(undefined);
      }
      throw error;
    }
  };

  // A touch editor leaves focus in the field the user was typing in (a
  // composer's title), and a picker sheet hands it back there.
  let focusAtOpen: Element | null = null;
  let rootElement: HTMLDivElement | undefined;

  // Focus restoration helper - used by both closeEditor and onOpenChange
  // When a value is saved, the component may remount (due to reactive updates),
  // so we fall back to finding the trigger by property ID if the anchor is stale.
  const restoreFocusToAnchor = () => {
    const propertyId = local.property.propertyId;
    const anchor = editorAnchor();
    const focusedAtOpen = focusAtOpen;

    setTimeout(() => {
      // Focus is back where the editor found it; moving it to the pill would
      // drop the phone keyboard.
      if (
        focusedAtOpen &&
        focusedAtOpen !== document.body &&
        document.activeElement === focusedAtOpen
      )
        return;

      // First try the stored anchor if it's still in the DOM
      if (anchor?.isConnected) {
        anchor.focus();
        return;
      }

      // Fallback: find the trigger by property ID (handles remount case). The
      // title row and side panel show the same ID, so prefer this root's own.
      const root = rootElement?.isConnected
        ? rootElement
        : document.querySelector(`[data-property-id="${propertyId}"]`);
      // Row actions can precede the value editor; restore focus to its trigger.
      const trigger = root?.querySelector<HTMLButtonElement>(
        'button:not([data-property-row-action])'
      );
      if (trigger) {
        trigger.focus();
      }
    }, 0);
  };

  // A property just added from Add property opens its value editor here,
  // through the same trigger a click uses, once its chip shows.
  const valueEditorRequests = useValueEditorRequests();
  createEffect(() => {
    const requested = valueEditorRequests?.pending();
    if (!requested || requested !== local.property.propertyDefinitionId) return;
    if (!local.canEdit || !rootElement?.isConnected) return;
    const trigger = rootElement.querySelector<HTMLElement>(
      'button:not([data-property-row-action])'
    );
    if (!trigger) return;
    // Claimed only by a chip still shown a frame later: a chip replaced
    // meanwhile leaves the request to its replacement.
    const frame = requestAnimationFrame(() => {
      if (!trigger.isConnected || !valueEditorRequests?.claim(requested)) {
        return;
      }
      // A toggle would save a value the user never chose; it takes focus.
      if (trigger.hasAttribute('data-property-toggle')) trigger.focus();
      else trigger.click();
    });
    onCleanup(() => cancelAnimationFrame(frame));
  });

  const value: PropertyRootContextValue = {
    property,
    pickedEntityName: (entityId) => {
      const current = picked();
      return current?.propertyDefinitionId ===
        local.property.propertyDefinitionId
        ? current.names.get(entityId)
        : undefined;
    },
    canEdit,
    get onSave() {
      return local.onSave && save;
    },
    get onEdit() {
      return local.onEdit;
    },
    editorOpen,
    editorSection,
    openEditor: (anchor, section) => {
      focusAtOpen = document.activeElement;
      if (anchor) setEditorAnchor(() => anchor);
      setEditorSection(section);
      setEditorOpen(true);
    },
    closeEditor: () => {
      setEditorOpen(false);
      restoreFocusToAnchor();
    },
    restoreFocus: restoreFocusToAnchor,
  };

  const children = () => {
    const content = local.children;
    return isRenderProp(content) ? untrack(() => content(property)) : content;
  };

  const handleOpenChange = (open: boolean) => {
    setEditorOpen(open);
    if (!open) {
      restoreFocusToAnchor();
    }
  };

  return (
    <PropertyRootContext.Provider value={value}>
      <Dropdown
        open={editorOpen()}
        onOpenChange={handleOpenChange}
        getAnchorRect={() => editorAnchor()?.getBoundingClientRect()}
        placement={virtualKeyboardVisible() ? 'top-start' : 'bottom-start'}
        fitViewport
      >
        <div
          ref={rootElement}
          class={cn('property-root', local.class)}
          data-property
          data-property-id={local.property.propertyId}
          data-property-type={local.property.valueType}
          {...rest}
        >
          {children()}
        </div>
      </Dropdown>
    </PropertyRootContext.Provider>
  );
}
