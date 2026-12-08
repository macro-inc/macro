import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { createMemo, createSignal } from 'solid-js';
import { VaultPicker } from '../../components/vault-picker';
import {
  type Read,
  useAgentRequestsContext,
} from '../../context/agent-requests-context';
import {
  type CredentialRequestEvent,
  canWidenToAllSites,
  normalizeHost,
  pickerItems,
  pickerQuery,
  type VaultPickerItem,
} from '../../core/request';
import type { RequestCard } from '../../primitives/request-card';

/**
 * The vault picker's content: the viewer's items that fit the request.
 * Picking answers the request and, once the answer is in, `onDone` closes the
 * sheet; a refused answer keeps it open beside the failure.
 */
export function VaultPickerPart(props: {
  request: CredentialRequestEvent;
  card: RequestCard;
  onDone: () => void;
  onAddNew: () => void;
}) {
  const context = useAgentRequestsContext();
  const [search, setSearch] = createSignal('');
  const typed = debouncedDependent(search);
  const [allSites, setAllSites] = createSignal(false);
  const page = context.createPickerItems(() =>
    pickerQuery(props.request, typed(), allSites())
  );
  // A search looks across every site.
  const widened = () => allSites() || typed().trim() !== '';
  const [busy, setBusy] = createSignal(false);
  const items = createMemo((): Read<VaultPickerItem[]> => {
    const read = page();
    if (read.t !== 'ready') return read;
    return {
      t: 'ready',
      value: pickerItems(
        read.value.items,
        props.request.need,
        props.request.host,
        widened()
      ),
    };
  });
  const ready = () => {
    const read = page();
    return read.t === 'ready' ? read.value : undefined;
  };
  async function pick(item: VaultPickerItem) {
    if (busy()) return;
    setBusy(true);
    const outcome = await props.card.answer(item.id);
    setBusy(false);
    if (outcome === 'shared' || outcome === 'sent_for_review') props.onDone();
  }
  return (
    <VaultPicker
      items={items()}
      more={ready()?.more ?? false}
      search={search()}
      onSearch={setSearch}
      host={props.request.host ? normalizeHost(props.request.host) : undefined}
      allSites={allSites()}
      canWiden={
        !widened() &&
        canWidenToAllSites(
          ready() ?? { items: [], more: false },
          props.request.need,
          props.request.host
        )
      }
      busy={busy()}
      onToggleAllSites={() => setAllSites((value) => !value)}
      onPick={(item) => fireAndForget(pick(item), 'agent-request-pick')}
      onAddNew={props.onAddNew}
      creatorName={context.displayName}
      loadLogo={context.loadLogo}
    />
  );
}
