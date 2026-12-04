import { MentionsMenuItem } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem';
import { createMentionPageLoader } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/createMentionPageLoader';
import { useEntityMention } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEntityMention';
import type { MentionItem } from '@core/component/LexicalMarkdown/utils/mentionsUtils';
import type { EntityBucket } from '@core/context/quickAccess/types';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { ActionDialogShell, Dialog, type ManagedDialogProps } from '@ui';
import { wrapIndex } from '@ui/utils/menuKeyboardNavigation';
import { createEffect, createMemo, createSignal, For, Show } from 'solid-js';

/** What the dialog says, in the caller's words. */
export type EntityPickerLabels = {
  title: string;
  search: string;
  searching: string;
  noResults: string;
  loadMore: string;
};

export type EntityPickerDialogProps = ManagedDialogProps & {
  labels: EntityPickerLabels;
  /** The mention search's buckets to look in. */
  buckets: EntityBucket[];
  /** Whether an item found can be picked; the rest are left out. */
  accepts: (entity: EntityData) => boolean;
  onPick: (entity: EntityData) => void;
};

const SHOWN = 8;

/**
 * Find an item to pick: the mention menu's search over `buckets`, narrowed
 * to what `accepts` takes. Arrows move, Enter picks, Escape closes.
 */
export function EntityPickerDialog(props: EntityPickerDialogProps) {
  const [search, setSearch] = createSignal('');
  const [index, setIndex] = createSignal(0);
  const searchTerm = debouncedDependent(search, 60);
  const source = useEntityMention({ buckets: props.buckets, searchTerm });
  const items = createMemo(() =>
    source.entities().filter((item) => props.accepts(item.data))
  );
  const selected = () => Math.min(index(), items().length - 1);
  const loading = () =>
    source.isLoading() || source.isLoadingMore() || search() !== searchTerm();

  // Page the search past items it doesn't take until a page of ones it does
  // shows; the loader ignores an unchanged frontier.
  const loadPage = createMentionPageLoader();
  createEffect(() => {
    if (source.isLoading() || search() !== searchTerm()) return;
    const raw = source.entities();
    loadPage({
      bucket: {
        id: 'documents',
        hasMore: source.hasMore,
        isLoadingMore: source.isLoadingMore,
        loadMore: source.loadMore,
      },
      query: searchTerm(),
      itemCount: raw.length,
      selectedIndex: items().length < SHOWN ? raw.length - 1 : -SHOWN,
    });
  });

  const pick = (item: MentionItem) => {
    if (item.kind !== 'entity' || !props.accepts(item.data)) return;
    props.onPick(item.data);
    props.onOpenChange(false);
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      class="w-120"
      aria-label={props.labels.title}
    >
      <ActionDialogShell class="max-h-[60dvh]">
        <div class="flex shrink-0 items-center gap-2 border-b border-edge-muted px-4 py-3">
          <SearchIcon class="size-4 shrink-0 text-ink-muted" />
          <input
            type="search"
            aria-label={props.labels.search}
            placeholder={props.labels.search}
            class="h-8 min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-ink-placeholder touch:text-base"
            value={search()}
            onInput={(event) => {
              setIndex(0);
              setSearch(event.currentTarget.value);
            }}
            on:keydown={(event) => {
              if (event.isComposing) return;
              const length = items().length;
              if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                event.preventDefault();
                if (length) {
                  const step = event.key === 'ArrowDown' ? 1 : -1;
                  setIndex(wrapIndex(selected(), length, step));
                }
              } else if (event.key === 'Enter') {
                event.preventDefault();
                const item = items()[selected()];
                if (item && !loading()) pick(item);
              }
            }}
          />
        </div>
        <div role="listbox" class="min-h-0 flex-1 overflow-y-auto py-1.5">
          <For each={items()}>
            {(item, itemIndex) => (
              <div role="option" aria-selected={selected() === itemIndex()}>
                <MentionsMenuItem
                  item={item}
                  index={itemIndex()}
                  selected={selected() === itemIndex()}
                  setIndex={setIndex}
                  itemAction={pick}
                  setOpen={(open) => {
                    if (!open) props.onOpenChange(false);
                  }}
                />
              </div>
            )}
          </For>
          <Show when={loading()}>
            <p role="status" class="px-4 py-2 text-xs text-ink-muted">
              {props.labels.searching}
            </p>
          </Show>
          <Show when={!items().length && !loading() && !source.hasMore()}>
            <p role="status" class="px-4 py-3 text-sm text-ink-muted">
              {props.labels.noResults}
            </p>
          </Show>
          <Show when={source.hasMore() && !loading()}>
            <button
              type="button"
              class="w-full px-4 py-2 text-left text-xs text-ink-muted hover:bg-hover"
              onClick={() => fireAndForget(source.loadMore(), 'entity-picker')}
            >
              {props.labels.loadMore}
            </button>
          </Show>
        </div>
      </ActionDialogShell>
    </Dialog>
  );
}
