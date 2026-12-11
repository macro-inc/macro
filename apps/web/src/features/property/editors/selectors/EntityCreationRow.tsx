import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { cn } from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { optionSelected } from './PropertyEntityRow';
import type { CreatedEntity, EntityCreation } from './types';

/** What the picker offers to create: the typed name, or a new one. */
type CreationOffer = { kind: 'named'; name: string } | { kind: 'composer' };

/**
 * The picker's offer to create what it lists. With nothing typed it opens the
 * full composer; a typed name no listed entity has is created at once, then
 * selected. A name is offered only once the search for it has answered, so a
 * match still loading is never created again.
 */
export function createEntityCreationOffer(options: {
  creation: Accessor<EntityCreation | undefined>;
  /** The row's index, after the listed entities. */
  rowIndex: Accessor<number>;
  setSelectedIndex: (index: number) => void;
  /** The search as typed. */
  query: Accessor<string>;
  /** Whether the listed entities answer `query`. */
  settled: Accessor<boolean>;
  listedNames: Accessor<readonly string[]>;
  onCreated: (created: CreatedEntity) => void;
  /** Closes the picker before the composer opens. */
  onOpenComposer: () => void;
}) {
  const [pending, setPending] = createSignal(false);
  // The user moved the highlight onto the row: it follows the row as pages
  // land above it, so Enter still creates rather than picking what slid in.
  let held = false;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const offer = createMemo((): CreationOffer | undefined => {
    if (!options.creation()) return undefined;
    const name = options.query().trim();
    if (!name) return { kind: 'composer' };
    if (!options.settled()) return undefined;
    const lower = name.toLowerCase();
    const listed = options
      .listedNames()
      .some((listedName) => listedName.trim().toLowerCase() === lower);
    return listed ? undefined : { kind: 'named', name };
  });

  createEffect(
    on(
      options.rowIndex,
      (index) => {
        if (held && offer()) options.setSelectedIndex(index);
      },
      { defer: true }
    )
  );

  const choose = async () => {
    const creation = options.creation();
    const current = offer();
    if (!creation || !current || pending()) return;
    if (current.kind === 'composer') {
      options.onOpenComposer();
      creation.openComposer();
      return;
    }
    setPending(true);
    try {
      const created = await creation.createNamed(current.name);
      // A picker closed meanwhile was dismissed; the entity stays listed.
      if (created && !disposed) options.onCreated(created);
    } finally {
      if (!disposed) setPending(false);
    }
  };

  const label = () => {
    const creation = options.creation();
    const current = offer();
    if (!creation || !current) return '';
    if (current.kind === 'composer') return creation.label();
    return creation.namedLabel(current.name);
  };

  return {
    offer,
    pending,
    label,
    choose,
    hold: (isHeld: boolean) => {
      held = isHeld;
    },
  };
}

/**
 * The create row below the listed entities, outside their scroller so it
 * stays in view, highlighted like one of them. A press keeps focus in the
 * search field, as the list's rows do.
 */
export function EntityCreationRow(props: {
  label: string;
  pending: boolean;
  highlighted: boolean;
  inSheet: boolean;
  /** The row's id as an option of the picker's listbox. */
  optionId?: string;
  /** With nothing else listed, the row is the picker's listbox on its own. */
  listbox?: { id: string; label: string; multiselectable?: boolean };
  multiselect: boolean;
  onChoose: () => void;
  onMouseEnter: () => void;
}) {
  const keepSearchFocus = (event: Event) => event.preventDefault();
  return (
    <div
      class={cn(
        'shrink-0 border-t border-edge-muted',
        props.inSheet ? 'px-4 py-2' : 'p-1.5'
      )}
      id={props.listbox?.id}
      role={props.listbox ? 'listbox' : undefined}
      aria-label={props.listbox?.label}
      aria-multiselectable={props.listbox?.multiselectable}
      onPointerDown={keepSearchFocus}
      onMouseDown={keepSearchFocus}
    >
      <div
        id={props.optionId}
        role={props.optionId ? 'option' : undefined}
        aria-selected={optionSelected({
          optionId: props.optionId,
          multiselect: props.multiselect,
          picked: false,
          highlighted: props.highlighted,
        })}
        aria-disabled={props.pending}
        class="rounded-lg w-full flex items-center gap-2 p-1.5 px-2 text-left text-ink font-normal cursor-default min-w-0 touch:min-h-12"
        classList={{ 'bg-hover': props.highlighted }}
        onClick={() => props.onChoose()}
        onMouseEnter={() => props.onMouseEnter()}
      >
        <div class="size-4 shrink-0 flex items-center text-ink-muted">
          <PlusIcon class="size-3.5" />
        </div>
        <span class="truncate min-w-0 flex-1">{props.label}</span>
        <Show when={props.pending}>
          <span role="status" class="shrink-0 text-xs text-ink-muted">
            {t('create.pickerCreating')}
          </span>
        </Show>
      </div>
    </div>
  );
}
