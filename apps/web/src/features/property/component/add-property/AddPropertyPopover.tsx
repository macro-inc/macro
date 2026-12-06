import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import PlusIcon from '@icon/system/regular/plus.svg';
import { cn, Dropdown } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
  For,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import { usePropertiesContext } from '../../context/PropertiesContext';
import { useAllProperties } from '../../editor/hooks/useAllProperties';
import { PickerRowsSkeleton } from '../../editors/picker-skeleton';
import { usePropertySelection } from '../../hooks/usePropertySelection';
import type { PropertyDefinitionDomain } from '../../types';
import { useSearchInputFocus } from '../../utils/focus';
import { PropertyDataTypeIcon } from '../../utils/PropertyDataTypeIcon';
import { propertyTypeLabel } from '../../utils/property-data-type';
import { CreatePropertyForm, type CreateStep } from './CreatePropertyForm';
import { createRecentProperties, sortByRecent } from './recent-properties';

/** Rows show before the list scrolls; each row is 32px. */
const VISIBLE_ROWS = 8;

type Step = { kind: 'choose' } | { kind: CreateStep };

type Row =
  | { kind: 'property'; property: PropertyDefinitionDomain }
  | { kind: 'create'; name: string };

/**
 * Add property, as a 320px popover under its chip. Step one searches the
 * properties the entity doesn't have yet, most recently used first, and offers
 * to create the typed name; step two creates it in the same popover. Picking
 * or creating adds the property and opens its chip's value editor.
 */
export function AddPropertyPopover(props: {
  open: boolean;
  anchor: () => HTMLElement | undefined;
  onClose: () => void;
}) {
  // A create in flight keeps the popover open: closing would drop the step
  // that adds the new property to the entity.
  const [busy, setBusy] = createSignal(false);
  // Focus goes back to the chip when the popover took it along (Escape, a
  // pick), never away from what an outside click focused.
  const close = () => {
    const anchor = props.anchor();
    props.onClose();
    requestAnimationFrame(() => {
      const active = document.activeElement;
      if (!active || active === document.body) anchor?.focus();
    });
  };
  return (
    <Dropdown
      open={props.open}
      onOpenChange={(open) => {
        if (!open && !busy()) close();
      }}
      getAnchorRect={() => props.anchor()?.getBoundingClientRect()}
      placement="bottom-start"
      fitViewport
    >
      <Dropdown.Content
        role="dialog"
        aria-label={t('propertyPopover.dialogLabel')}
        class="flex w-80 max-h-100 flex-col overflow-hidden p-0"
        // Escape goes back a step first; the capture listener below owns it.
        onEscapeKeyDown={(event: KeyboardEvent) => event.preventDefault()}
        onInteractOutside={(event: Event) => {
          // The chip toggles the popover itself.
          const target = event.target;
          const onAnchor =
            target instanceof Node && props.anchor()?.contains(target);
          if (onAnchor || busy()) event.preventDefault();
        }}
        onOpenAutoFocus={(event: Event) => event.preventDefault()}
      >
        <AddPropertyBody onClose={close} busy={busy()} onBusy={setBusy} />
      </Dropdown.Content>
    </Dropdown>
  );
}

function AddPropertyBody(props: {
  onClose: () => void;
  busy: boolean;
  onBusy: (busy: boolean) => void;
}) {
  const ctx = usePropertiesContext();
  const userId = useUserId();
  const recent = createRecentProperties(userId);
  const [step, setStep] = createSignal<Step>({ kind: 'choose' });
  const [query, setQuery] = createSignal('');

  let body: HTMLDivElement | undefined;
  // Typing while the menu itself or the page holds focus (the menu focuses
  // itself as it opens) goes to the step's field, not the menu's typeahead.
  const redirectTyping = (event: KeyboardEvent) => {
    if (event.key.length !== 1 || event.metaKey || event.ctrlKey) return;
    const active = document.activeElement;
    if (!body || !active || body.contains(active)) return;
    if (active !== document.body && !active.contains(body)) return;
    body.querySelector('input')?.focus();
  };

  // Escape steps back, then closes. The capture phase runs before app
  // hotkeys, which would otherwise take it.
  const handleKeys = (event: KeyboardEvent) => {
    if (event.key !== 'Escape') {
      redirectTyping(event);
      return;
    }
    // Escape belongs to the IME, not this popover or the app.
    if (event.isComposing || event.keyCode === 229) {
      event.stopImmediatePropagation();
      return;
    }
    event.preventDefault();
    event.stopImmediatePropagation();
    if (props.busy) return;
    const current = step();
    if (current.kind === 'options') setStep({ kind: 'create' });
    else if (current.kind === 'create') setStep({ kind: 'choose' });
    else props.onClose();
  };
  onMount(() =>
    window.addEventListener('keydown', handleKeys, { capture: true })
  );
  onCleanup(() =>
    window.removeEventListener('keydown', handleKeys, { capture: true })
  );

  const added = (definitionId: string) => {
    recent.rememberProperty(definitionId);
    ctx.addDefinitions([definitionId], { openValueEditor: true });
    props.onClose();
  };

  return (
    // Keys typed here stay out of the menu's typeahead and item navigation.
    <div
      ref={body}
      class="flex min-h-0 flex-1 flex-col"
      onKeyDown={(event) => {
        if (event.key !== 'Escape') event.stopPropagation();
      }}
    >
      <Switch>
        <Match when={step().kind === 'choose'}>
          <ChooseStep
            query={query()}
            onQuery={setQuery}
            recentIds={recent.ids()}
            onPick={(property) => {
              const interaction = beginInteraction('property.add.pick', {
                attributes: {
                  'property.definition_id': property.id,
                  'entity.type': ctx.entityType,
                  ...(ctx.entityId ? { 'entity.id': ctx.entityId } : {}),
                },
              });
              // The background add runs in the pick's trace.
              interaction.span.run(() => added(property.id));
              interaction.end();
            }}
            onCreate={() => setStep({ kind: 'create' })}
          />
        </Match>
        <Match when={step().kind !== 'choose'}>
          <CreatePropertyForm
            initialName={query().trim()}
            step={step().kind === 'options' ? 'options' : 'create'}
            onStep={(next) => setStep({ kind: next })}
            onBack={() => setStep({ kind: 'choose' })}
            defaultOwner={recent.owner()}
            onOwnerChosen={recent.rememberOwner}
            onCreated={added}
            onBusy={props.onBusy}
          />
        </Match>
      </Switch>
    </div>
  );
}

function ChooseStep(props: {
  query: string;
  onQuery: (query: string) => void;
  recentIds: readonly string[];
  onPick: (property: PropertyDefinitionDomain) => void;
  onCreate: () => void;
}) {
  const ctx = usePropertiesContext();
  const allProperties = useAllProperties(
    () => true,
    () => ctx.entityType
  );
  // A row that pins properties offers its unpinned ones again, to pin them.
  const shownProperties = () => {
    const pinned = ctx.pinnedPropertyIds?.();
    const properties = ctx.properties();
    return pinned
      ? properties.filter((property) => pinned.includes(property.propertyId))
      : properties;
  };
  const takenIds = () => [
    ...shownProperties().map((property) => property.propertyDefinitionId),
    ...ctx.selectorHiddenDefinitionIds(),
  ];
  const { filteredProperties } = usePropertySelection(
    takenIds,
    allProperties,
    () => props.query
  );
  const pending = () => allProperties.isPending();
  const name = () => props.query.trim();
  const exactMatch = () => {
    const typed = name().toLowerCase();
    return allProperties().some(
      (property) => property.displayName.trim().toLowerCase() === typed
    );
  };
  const rows = createMemo<Row[]>(() => {
    const properties = sortByRecent(filteredProperties(), props.recentIds).map(
      (property): Row => ({ kind: 'property', property })
    );
    // Offered while the catalog loads too: the server refuses a taken name.
    return name() && !exactMatch()
      ? [...properties, { kind: 'create', name: name() }]
      : properties;
  });
  const [active, setActive] = createSignal(0);
  const activeIndex = () => Math.min(active(), Math.max(rows().length - 1, 0));
  const listId = createUniqueId();
  const rowId = (index: number) => `${listId}-${index}`;

  const choose = (row: Row | undefined) => {
    if (!row) return;
    if (row.kind === 'create') props.onCreate();
    else props.onPick(row.property);
  };

  const move = (delta: number) => {
    const count = rows().length;
    if (count === 0) return;
    const next = (activeIndex() + delta + count) % count;
    setActive(next);
    document.getElementById(rowId(next))?.scrollIntoView({ block: 'nearest' });
  };

  let input: HTMLInputElement | undefined;
  // Focus as it mounts (keeping the iOS keyboard from the opening tap), and
  // again after the menu focuses itself, as the property pickers do.
  onMount(() => input?.focus());
  useSearchInputFocus(() => input);

  const propertyRows = () =>
    rows().filter(
      (row): row is Extract<Row, { kind: 'property' }> =>
        row.kind === 'property'
    );
  const createRow = () => rows().find((row) => row.kind === 'create');

  return (
    <>
      <div class="p-2 pb-1">
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-autocomplete="list"
          aria-label={t('propertyPopover.searchLabel')}
          aria-activedescendant={
            rows().length ? rowId(activeIndex()) : undefined
          }
          placeholder={t('propertyPopover.searchPlaceholder')}
          class="h-9 w-full rounded-lg border border-edge-muted bg-transparent px-2.5 text-sm text-ink outline-none placeholder:text-ink-placeholder focus:border-accent"
          value={props.query}
          onInput={(event) => {
            props.onQuery(event.currentTarget.value);
            setActive(0);
          }}
          onKeyDown={(event) => {
            if (event.isComposing || event.keyCode === 229) return;
            if (
              event.key === 'ArrowDown' ||
              (event.ctrlKey && event.key === 'j')
            ) {
              event.preventDefault();
              move(1);
            } else if (
              event.key === 'ArrowUp' ||
              (event.ctrlKey && event.key === 'k')
            ) {
              event.preventDefault();
              move(-1);
            } else if (event.key === 'Enter') {
              event.preventDefault();
              choose(rows()[activeIndex()]);
            }
          }}
        />
      </div>
      {/* One listbox holds the results and the create row below them. */}
      <div
        id={listId}
        role="listbox"
        aria-label={t('propertyPopover.resultsLabel')}
        class="flex min-h-0 flex-col"
      >
        <div
          class="min-h-0 overflow-y-auto overscroll-contain px-1.5 pb-1.5"
          style={{ 'max-height': `${VISIBLE_ROWS * 32 + 6}px` }}
        >
          <For each={propertyRows()}>
            {(row, index) => (
              <ResultRow
                id={rowId(index())}
                active={activeIndex() === index()}
                onHover={() => setActive(index())}
                onChoose={() => choose(row)}
              >
                <PropertyDataTypeIcon property={row.property} class="size-4" />
                <span class="min-w-0 flex-1 truncate">
                  {row.property.displayName}
                </span>
                <span class="shrink-0 text-xs text-ink-extra-muted">
                  {propertyTypeLabel(row.property)}
                </span>
              </ResultRow>
            )}
          </For>
          <Show when={pending() && propertyRows().length === 0}>
            <PickerRowsSkeleton
              label={t('propertyPopover.loading')}
              count={3}
            />
          </Show>
          <Show when={!pending() && rows().length === 0}>
            <p class="px-2 py-2 text-sm text-ink-muted">
              {t('propertyPopover.noMatches')}
            </p>
          </Show>
        </div>
        <Show when={createRow()}>
          {(row) => (
            <div class="border-t border-edge-muted p-1.5">
              <ResultRow
                id={rowId(rows().length - 1)}
                active={activeIndex() === rows().length - 1}
                onHover={() => setActive(rows().length - 1)}
                onChoose={() => choose(row())}
              >
                <PlusIcon class="size-4 text-ink-muted" />
                <span class="min-w-0 flex-1 truncate">
                  {t('propertyPopover.createNamed', { name: row().name })}
                </span>
                <kbd class="shrink-0 font-sans text-xs text-ink-extra-muted">
                  ↵
                </kbd>
              </ResultRow>
            </div>
          )}
        </Show>
      </div>
    </>
  );
}

function ResultRow(props: {
  id: string;
  active: boolean;
  onHover: () => void;
  onChoose: () => void;
  children: JSX.Element;
}) {
  return (
    // The search field keeps focus; it names the active row for assistive tech.
    <div
      id={props.id}
      role="option"
      aria-selected={props.active}
      class={cn(
        'flex h-8 cursor-default items-center gap-2 rounded-md px-2 text-sm text-ink',
        props.active && 'bg-hover'
      )}
      onMouseMove={() => {
        if (!props.active) props.onHover();
      }}
      onMouseDown={(event) => event.preventDefault()}
      onClick={props.onChoose}
    >
      {props.children}
    </div>
  );
}
