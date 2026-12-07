import { PortalMountContext } from '@ui/utils/portal-mount';
import {
  type Accessor,
  createRoot,
  createSignal,
  type JSX,
  onCleanup,
  untrack,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { createComponent, insert } from 'solid-js/web';
import type { ElementSpec } from '../core/element-spec';
import { SLOT_ATTRIBUTE, UI_ATTRIBUTE } from '../core/markers';
import {
  attributeName,
  formatAttribute,
  normalize,
  type PropertySpecs,
  type PropertyValues,
  parseAttribute,
} from '../core/properties';
import { joinElement, portalMount } from './page';

/** What an element's render function gets from its host element. */
export type ElementContext<Specs extends PropertySpecs> = {
  host: HTMLElement;
  /** The element's properties, read reactively. */
  props: PropertyValues<Specs>;
  /** Change a property from inside, as a person's action does. */
  set<Name extends keyof Specs & string>(
    name: Name,
    value: PropertyValues<Specs>[Name]
  ): void;
  /** The nodes the page put in a slot (`slot="<name>"`; the default slot
   * holds every child without one). */
  slot(name?: string): Accessor<Node[]>;
  /** Render a slot's nodes here. While they are not rendered (a closed
   * dialog's body) they wait, hidden, inside the element, so the page still
   * finds them by id. */
  place(name?: string): JSX.Element;
  /** Dispatch a bubbling event from the host. */
  emit(type: string, detail?: unknown): void;
  /** Set the value the element contributes to its form. */
  setFormValue(value: string | null): void;
  /** A form-associated element inside a disabled `<fieldset>`. */
  formDisabled: Accessor<boolean>;
  /** Run when the element's form resets; restore the initial value here. */
  onFormReset(reset: () => void): void;
  /** Implement one of the spec's methods while the element is rendered. */
  method(name: string, implementation: () => void): void;
};

export type ElementRender<Specs extends PropertySpecs> = (
  context: ElementContext<Specs>
) => JSX.Element;

const DEFAULT_SLOT = '';

/** What `focus()` on an element moves to: its first control. */
/** What a list built from the element's children reads. */
const OPTION_SELECTOR = 'option, optgroup, hr';

const FOCUSABLE =
  'button:not([disabled]), input:not([disabled]):not([type=hidden]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"]), [contenteditable=true]';

// The element's own plumbing, keyed by symbols so no property or method a
// spec declares (`value`, `close`) can shadow it.
const READ = Symbol('read');
const WRITE = Symbol('write');
const CALL = Symbol('call');

/**
 * Defines a custom element that renders a Solid component into itself (light
 * DOM, so Kobalte's focus and outside-click handling see one document). The
 * element keeps the page's children as slots, reads its attributes and
 * properties reactively, and gives them up again when it is removed for good.
 */
export function defineElement<Specs extends PropertySpecs>(
  definition: ElementSpec<Specs>,
  render: ElementRender<Specs>
) {
  if (customElements.get(definition.tag)) return;

  const propertyNames = Object.keys(definition.properties);
  const attributes = new Map(
    propertyNames
      .filter((name) => !definition.properties[name].propertyOnly)
      .map((name) => [attributeName(name), name])
  );

  class MacroElement extends HTMLElement {
    static observedAttributes = [...attributes.keys()];
    static formAssociated = definition.formAssociated ?? false;

    #state = createStore<Record<string, unknown>>({});
    #slots = new Map<string, Accessor<Node[]>>();
    #setSlots = new Map<string, (nodes: Node[]) => void>();
    #internals = definition.formAssociated ? this.attachInternals() : null;
    #root: HTMLElement | null = null;
    /** Where the page's nodes wait while nothing renders them. */
    #parking: HTMLElement | null = null;
    #dispose: (() => void) | null = null;
    #observer: MutationObserver | null = null;
    #reflecting = false;
    #methods = new Map<string, () => void>();
    #formDisabled = createSignal(false);
    #formReset: (() => void) | null = null;

    formDisabledCallback(disabled: boolean) {
      this.#formDisabled[1](disabled);
    }

    formResetCallback() {
      this.#formReset?.();
    }

    /** Focus lands on the control inside, as a label or script expects. */
    override focus(options?: FocusOptions) {
      const control = this.#root?.querySelector<HTMLElement>(FOCUSABLE);
      if (control) control.focus(options);
      else super.focus(options);
    }

    connectedCallback() {
      if (this.#dispose) return;
      this.setAttribute(UI_ATTRIBUTE, '');
      for (const [attribute, name] of attributes)
        this.#read(name, this.getAttribute(attribute));
      this.#upgradeProperties();
      const children = [...this.childNodes];
      this.#createParking();
      this.#assign(children);
      this.#mount();
    }

    disconnectedCallback() {
      // Moving an element disconnects and reconnects it in one task; only an
      // element still out of the document after it is gone for good.
      queueMicrotask(() => {
        if (this.isConnected || !this.#dispose) return;
        this.#unmount();
      });
    }

    attributeChangedCallback(
      attribute: string,
      _old: string | null,
      value: string | null
    ) {
      if (this.#reflecting) return;
      const name = attributes.get(attribute);
      if (name) this.#read(name, value);
    }

    /** A property the page set before this element was defined is an own
     * property that hides the accessor: take its value over. */
    #upgradeProperties() {
      for (const name of propertyNames) {
        if (!Object.hasOwn(this, name)) continue;
        const value: unknown = Reflect.get(this, name);
        Reflect.deleteProperty(this, name);
        this[WRITE](name, value, !!definition.properties[name].reflect);
      }
    }

    #read(name: string, value: string | null) {
      this.#state[1](name, parseAttribute(definition.properties[name], value));
    }

    [WRITE](name: string, value: unknown, reflect: boolean) {
      const spec = definition.properties[name];
      const normalized = normalize(spec, value);
      this.#state[1](name, normalized);
      if (!reflect || spec.propertyOnly) return;
      const attribute = formatAttribute(spec.kind, normalized);
      this.#reflecting = true;
      if (attribute === null) this.removeAttribute(attributeName(name));
      else this.setAttribute(attributeName(name), attribute);
      this.#reflecting = false;
    }

    [READ](name: string) {
      return this.#state[0][name];
    }

    [CALL](name: string) {
      this.#methods.get(name)?.();
    }

    #slot(name: string) {
      const existing = this.#slots.get(name);
      if (existing) return existing;
      const [nodes, setNodes] = createSignal<Node[]>([]);
      this.#slots.set(name, nodes);
      this.#setSlots.set(name, setNodes);
      return nodes;
    }

    /** Add the page's nodes to their slots and mark them as the page's. */
    #assign(nodes: Node[]) {
      const grouped = new Map<string, Node[]>();
      for (const node of nodes) {
        if (node === this.#root) continue;
        const name =
          node instanceof Element
            ? (node.getAttribute('slot') ?? DEFAULT_SLOT)
            : DEFAULT_SLOT;
        // Another element placed here keeps Macro's styles; only the page's
        // own markup is a slot.
        if (node instanceof Element && !node.localName.startsWith('macro-'))
          node.setAttribute(SLOT_ATTRIBUTE, '');
        grouped.set(name, [...(grouped.get(name) ?? []), node]);
        this.#parking?.append(node);
      }
      // Added to what the slot holds: the parser hands an element its
      // children after it connects, a few at a time.
      for (const [name, slotted] of grouped) {
        const current = this.#slot(name);
        this.#setSlots.get(name)?.([...current(), ...slotted]);
      }
    }

    #createParking() {
      const parking = document.createElement('div');
      parking.hidden = true;
      this.#parking = parking;
      this.append(parking);
    }

    /** Nodes a render stopped showing go back to the parking. */
    #park(nodes: Node[]) {
      queueMicrotask(() => {
        for (const node of nodes)
          if (this.isConnected && !node.isConnected && this.#owns(node))
            this.#parking?.append(node);
      });
    }

    #owns(node: Node) {
      for (const nodes of this.#slots.values())
        if (nodes().includes(node)) return true;
      return false;
    }

    /** A field Macro's component rendered, not the page's or another
     * element's. */
    #ownsField(target: EventTarget | null) {
      if (!(target instanceof Element)) return false;
      return target.closest(`[${SLOT_ATTRIBUTE}], [${UI_ATTRIBUTE}]`) === this;
    }

    #ownNode(node: Node) {
      return node === this.#root || node === this.#parking;
    }

    #mount() {
      const root = document.createElement('div');
      root.style.display = 'contents';
      // The `change` events of the element's own inner fields stop here: the
      // element sends its own, from itself, with the value it settled on.
      // The page's fields and other elements placed inside pass through.
      // (`input` events are left alone; Solid listens for them on the
      // document.)
      root.addEventListener('change', (event) => {
        if (this.#ownsField(event.target)) event.stopPropagation();
      });
      this.#root = root;
      this.append(root);
      const context = this.#context();
      createRoot((dispose) => {
        joinElement(this);
        // Menus, tooltips and dialogs portal into the page's shared root,
        // which carries Macro's styles, instead of the bare `<body>`.
        const mount = portalMount();
        insert(root, () =>
          createComponent(PortalMountContext.Provider, {
            value: mount,
            // Rendered once: a prop read in the render body is a snapshot,
            // never a reason to render the element again.
            get children() {
              return untrack(() => render(context));
            },
          })
        );
        this.#dispose = dispose;
      });

      // The page may append, replace or set the text of the element's
      // children after it renders: what it adds goes to the slots, and the
      // rendered root stays.
      this.#observer = new MutationObserver((records) => {
        const parking = this.#parking;
        if (parking && records.some((record) => this.#changesSlot(record)))
          this.#refreshSlots(parking);
        const added = [...this.childNodes].filter(
          (node) => !this.#ownNode(node)
        );
        const intact = root.parentNode === this && parking?.parentNode === this;
        if (added.length === 0 && intact) return;
        this.#observer?.disconnect();
        if (!intact) {
          // The page replaced every child (`textContent = …`): every slot
          // starts over, and the nodes it replaced leave the page.
          for (const setNodes of this.#setSlots.values()) setNodes([]);
          parking?.replaceChildren();
          if (parking) this.append(parking);
          this.append(root);
        }
        if (added.length > 0) this.#assign(added);
        this.#observe();
      });
      this.#observe();
    }

    /**
     * The element's own children, and what the page does to the nodes it
     * placed that are not shown: removing one, or changing an option.
     */
    #observe() {
      this.#observer?.observe(this, { childList: true });
      if (!this.#parking) return;
      this.#observer?.observe(this.#parking, {
        childList: true,
        subtree: true,
        attributes: true,
        characterData: true,
      });
    }

    /** The page removed a node it placed here, or changed an option that a
     * list reads. Not the page's markup changing inside another element. */
    #changesSlot(record: MutationRecord) {
      if (record.target === this) return false;
      if (record.target === this.#parking)
        return [...record.removedNodes].some((node) => !node.isConnected);
      const element =
        record.target instanceof Element
          ? record.target
          : record.target.parentElement;
      const option = element?.closest(OPTION_SELECTOR);
      return option?.closest(`[${UI_ATTRIBUTE}]`) === this;
    }

    /** Slots drop the nodes the page removed, and lists read their options
     * again. */
    #refreshSlots(parking: HTMLElement) {
      for (const [name, nodes] of this.#slots) {
        const kept = nodes().filter(
          (node) => node.isConnected || parking.contains(node)
        );
        this.#setSlots.get(name)?.(kept);
      }
    }

    #unmount() {
      // The page's nodes still in its hands: inside the element, or in a
      // portal it rendered; not ones the page removed itself.
      const kept = [...this.#slots.values()].flatMap((nodes) =>
        nodes().filter((node) => node.isConnected || this.contains(node))
      );
      this.#observer?.disconnect();
      this.#observer = null;
      this.#dispose?.();
      this.#dispose = null;
      this.#root?.remove();
      this.#root = null;
      this.#formReset = null;
      const parking = this.#parking;
      this.#parking = null;
      this.#methods.clear();
      // Hand the page its nodes back, so the element renders again if it
      // returns.
      for (const node of kept) {
        if (node instanceof Element) node.removeAttribute(SLOT_ATTRIBUTE);
        this.append(node);
      }
      parking?.remove();
      for (const setNodes of this.#setSlots.values()) setNodes([]);
    }

    #context(): ElementContext<Specs> {
      const state = this.#state[0];
      const props = Object.defineProperties(
        {},
        Object.fromEntries(
          propertyNames.map((name) => [
            name,
            { enumerable: true, get: () => state[name] },
          ])
        )
      );
      return {
        host: this,
        // The getters above give each property its declared kind; the record
        // type cannot express that per key.
        props: props as PropertyValues<Specs>,
        set: (name, value) =>
          this[WRITE](name, value, !!definition.properties[name].reflect),
        slot: (name = DEFAULT_SLOT) => this.#slot(name),
        // Read inside the JSX expression that shows the nodes, so its cleanup
        // runs when they stop being shown.
        place: (name = DEFAULT_SLOT) => {
          const shown = this.#slot(name)();
          onCleanup(() => this.#park(shown));
          return shown;
        },
        emit: (type, detail) =>
          this.dispatchEvent(
            new CustomEvent(type, { bubbles: true, composed: true, detail })
          ),
        setFormValue: (value) => this.#internals?.setFormValue(value),
        method: (name, implementation) =>
          this.#methods.set(name, implementation),
        formDisabled: this.#formDisabled[0],
        onFormReset: (reset) => {
          this.#formReset = reset;
        },
      };
    }
  }

  for (const name of propertyNames) {
    Object.defineProperty(MacroElement.prototype, name, {
      configurable: true,
      enumerable: true,
      get(this: MacroElement) {
        return this[READ](name);
      },
      set(this: MacroElement, value: unknown) {
        this[WRITE](name, value, !!definition.properties[name].reflect);
      },
    });
  }

  for (const name of Object.keys(definition.methods ?? {})) {
    Object.defineProperty(MacroElement.prototype, name, {
      configurable: true,
      value(this: MacroElement) {
        this[CALL](name);
      },
    });
  }

  customElements.define(definition.tag, MacroElement);
}
