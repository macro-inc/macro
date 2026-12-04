import { t } from '@app/lib/i18n';
import { Button, cn, Input } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { ItemLogo } from '../../passwords/components/item-logo';
import type { Read } from '../context/agent-requests-context';
import { normalizeHost, type VaultPickerItem } from '../core/request';

function PickerRow(props: {
  item: VaultPickerItem;
  creatorName: string;
  onPick: () => void;
  loadLogo: (domain: string) => Promise<string | undefined>;
}) {
  const site = () =>
    props.item.url ? normalizeHost(props.item.url) : undefined;
  return (
    <li class="min-w-0">
      <button
        type="button"
        data-press-surface
        onClick={props.onPick}
        class="flex h-12 w-full min-w-0 items-center gap-3 rounded-lg px-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-accent not-touch:hover:bg-hover touch:min-h-14"
      >
        <ItemLogo
          name={props.item.name}
          kind={props.item.kind}
          url={props.item.url}
          loadLogo={props.loadLogo}
        />
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="truncate text-sm text-ink">{props.item.name}</span>
          <span class="truncate text-xs text-ink-muted">
            {[site(), t('agentRequests.addedBy', { name: props.creatorName })]
              .filter(Boolean)
              .join(' · ')}
          </span>
        </span>
        <span
          class={cn(
            'shrink-0 rounded-full border border-edge-muted px-2 py-0.5 text-xs',
            props.item.canGrantToAgent ? 'text-ink' : 'text-ink-muted'
          )}
        >
          {props.item.canGrantToAgent
            ? t('agentRequests.sharesNow')
            : t('agentRequests.goesToReview')}
        </span>
      </button>
    </li>
  );
}

/**
 * The viewer's vault items that fit a request, to pick one. Rows show names,
 * sites, who added them and whether picking shares at once or goes to
 * review: no values and no copy controls.
 */
export function VaultPicker(props: {
  items: Read<VaultPickerItem[]>;
  /** The vault has more items than the page holds. */
  more: boolean;
  search: string;
  onSearch: (text: string) => void;
  /** The site the items are filtered to, when they are. */
  host: string | undefined;
  allSites: boolean;
  /** Other sites have items of this kind. */
  canWiden: boolean;
  busy: boolean;
  onToggleAllSites: () => void;
  onPick: (item: VaultPickerItem) => void;
  onAddNew: () => void;
  creatorName: (userId: string) => string;
  loadLogo: (domain: string) => Promise<string | undefined>;
}) {
  return (
    <div class="flex min-h-0 flex-col gap-2" aria-busy={props.busy}>
      <p class="px-4 text-xs text-ink-muted">{t('agentRequests.pickerHint')}</p>
      <div class="px-4">
        <Input
          type="search"
          aria-label={t('agentRequests.pickerSearch')}
          placeholder={t('agentRequests.pickerSearch')}
          value={props.search}
          onInput={(event) => props.onSearch(event.currentTarget.value)}
        />
      </div>
      <Show when={props.host && (props.canWiden || props.allSites)}>
        <div class="px-4">
          <Button size="sm" variant="ghost" onClick={props.onToggleAllSites}>
            {props.allSites
              ? t('agentRequests.showMatchingSites', { host: props.host ?? '' })
              : t('agentRequests.showAllSites')}
          </Button>
        </div>
      </Show>
      <Switch>
        <Match when={props.items.t === 'loading'}>
          <p class="px-4 py-6 text-sm text-ink-muted">
            {t('agentRequests.pickerLoading')}
          </p>
        </Match>
        <Match when={props.items.t === 'failed'}>
          <p role="alert" class="px-4 py-6 text-sm text-ink-muted">
            {t('agentRequests.pickerFailed')}
          </p>
        </Match>
        <Match
          when={
            props.items.t === 'ready' && props.items.value.length > 0
              ? props.items.value
              : undefined
          }
        >
          {(items) => (
            <div
              class="min-h-0 overflow-y-auto"
              classList={{ 'pointer-events-none opacity-60': props.busy }}
            >
              <ul class="flex min-w-0 flex-col gap-px px-2 py-1">
                <For each={items()}>
                  {(item) => (
                    <PickerRow
                      item={item}
                      creatorName={props.creatorName(item.creatorId)}
                      onPick={() => props.onPick(item)}
                      loadLogo={props.loadLogo}
                    />
                  )}
                </For>
              </ul>
              <Show when={props.more}>
                <p class="px-4 py-2 text-xs text-ink-muted">
                  {t('agentRequests.pickerMore')}
                </p>
              </Show>
            </div>
          )}
        </Match>
        <Match when={props.items.t === 'ready'}>
          <div class="flex flex-col items-start gap-2 px-4 py-6">
            <p class="text-sm text-ink-muted">
              {t('agentRequests.pickerEmpty')}
            </p>
            <Button size="sm" variant="secondary" onClick={props.onAddNew}>
              {t('agentRequests.addNew')}
            </Button>
          </div>
        </Match>
      </Switch>
    </div>
  );
}
