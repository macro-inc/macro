import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import { ItemList } from '../../passwords/components/item-list';
import type { PasswordItem } from '../../passwords/core/types';
import type { Read } from '../context/agent-requests-context';

/**
 * The viewer's vault items that fit a request, to pick one. Rows show names
 * and sites only: no values and no copy controls.
 */
export function VaultPicker(props: {
  items: Read<PasswordItem[]>;
  /** The site the items are filtered to, when they are. */
  host: string | undefined;
  allSites: boolean;
  /** Other sites have items of this kind. */
  canWiden: boolean;
  busy: boolean;
  onToggleAllSites: () => void;
  onPick: (item: PasswordItem) => void;
  onAddNew: () => void;
  loadLogo: (domain: string) => Promise<string | undefined>;
}) {
  return (
    <div class="flex min-h-0 flex-col gap-2" aria-busy={props.busy}>
      <p class="px-4 text-xs text-ink-muted">{t('agentRequests.pickerHint')}</p>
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
              <ItemList
                items={items()}
                drafts={[]}
                onSelect={props.onPick}
                onSelectDraft={() => undefined}
                loadLogo={props.loadLogo}
                groupBy="none"
              />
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
