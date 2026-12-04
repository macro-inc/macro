import { t } from '@app/lib/i18n';
import { MentionsMenuItem } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/components/MentionsMenuItem';
import { createMentionPageLoader } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/createMentionPageLoader';
import { useEntityMention } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useEntityMention';
import type { MentionItem } from '@core/component/LexicalMarkdown/utils/mentionsUtils';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { ActionDialogShell, Dialog, type ManagedDialogProps } from '@ui';
import { wrapIndex } from '@ui/utils/menuKeyboardNavigation';
import { createEffect, createMemo, createSignal, For, Show } from 'solid-js';

/** The artifact someone picked to embed. */
export type PickedArtifact = { id: string; name: string };

export type ArtifactPickerDialogProps = ManagedDialogProps & {
  onPick: (artifact: PickedArtifact) => void;
};

const SHOWN = 8;

/**
 * Find an artifact to embed: the mention menu's document search, narrowed to
 * artifacts. Arrows move, Enter picks, Escape closes.
 */
export function ArtifactPickerDialog(props: ArtifactPickerDialogProps) {
  const [search, setSearch] = createSignal('');
  const [index, setIndex] = createSignal(0);
  const searchTerm = debouncedDependent(search, 60);
  const source = useEntityMention({ buckets: ['document'], searchTerm });
  const items = createMemo(() =>
    source
      .entities()
      .filter(
        (item) =>
          item.data.type === 'document' && item.data.fileType === 'artifact'
      )
  );
  const selected = () => Math.min(index(), items().length - 1);
  const loading = () =>
    source.isLoading() || source.isLoadingMore() || search() !== searchTerm();

  // Page the document search past other file types until a page of
  // artifacts shows; the loader ignores an unchanged frontier.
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
    if (item.kind !== 'entity' || item.data.type !== 'document') return;
    props.onPick({ id: item.id, name: item.data.name });
    props.onOpenChange(false);
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      class="w-120"
      aria-label={t('artifacts.embedPickTitle')}
    >
      <ActionDialogShell class="max-h-[60dvh]">
        <div class="flex shrink-0 items-center gap-2 border-b border-edge-muted px-4 py-3">
          <SearchIcon class="size-4 shrink-0 text-ink-muted" />
          <input
            type="search"
            aria-label={t('artifacts.embedSearch')}
            placeholder={t('artifacts.embedSearch')}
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
              {t('artifacts.embedSearching')}
            </p>
          </Show>
          <Show when={!items().length && !loading() && !source.hasMore()}>
            <p role="status" class="px-4 py-3 text-sm text-ink-muted">
              {t('artifacts.embedNoResults')}
            </p>
          </Show>
          <Show when={source.hasMore() && !loading()}>
            <button
              type="button"
              class="w-full px-4 py-2 text-left text-xs text-ink-muted hover:bg-hover"
              onClick={() =>
                fireAndForget(source.loadMore(), 'artifact-picker')
              }
            >
              {t('artifacts.embedLoadMore')}
            </button>
          </Show>
        </div>
      </ActionDialogShell>
    </Dialog>
  );
}
