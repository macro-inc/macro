import { fireAndForget } from '@core/util/fireAndForget';
import { createMemo, createSignal } from 'solid-js';
import type { PasswordItem } from '../../../passwords/core/types';
import { VaultPicker } from '../../components/vault-picker';
import {
  type Read,
  useAgentRequestsContext,
} from '../../context/agent-requests-context';
import {
  type AgentRequestEvent,
  canWidenToAllSites,
  normalizeHost,
  pickerItems,
} from '../../core/request';
import type { RequestCard } from '../../primitives/request-card';

/**
 * The vault picker's content: the viewer's items that fit the request.
 * Picking answers the request and, once the answer is in, `onDone` closes the
 * sheet; a refused answer keeps it open beside the failure.
 */
export function VaultPickerPart(props: {
  request: AgentRequestEvent;
  card: RequestCard;
  onDone: () => void;
  onAddNew: () => void;
}) {
  const context = useAgentRequestsContext();
  const vault = context.createVaultItems(() => true);
  const [allSites, setAllSites] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const items = createMemo((): Read<PasswordItem[]> => {
    const read = vault();
    if (read.t !== 'ready') return read;
    return {
      t: 'ready',
      value: pickerItems(
        read.value,
        props.request.need,
        props.request.host,
        allSites()
      ),
    };
  });
  const canWiden = () => {
    const read = vault();
    return (
      read.t === 'ready' &&
      canWidenToAllSites(read.value, props.request.need, props.request.host)
    );
  };
  async function pick(item: PasswordItem) {
    if (busy()) return;
    setBusy(true);
    const outcome = await props.card.answer(item.id);
    setBusy(false);
    if (outcome === 'shared' || outcome === 'sent_for_review') props.onDone();
  }
  return (
    <VaultPicker
      items={items()}
      host={props.request.host ? normalizeHost(props.request.host) : undefined}
      allSites={allSites()}
      canWiden={canWiden()}
      busy={busy()}
      onToggleAllSites={() => setAllSites((value) => !value)}
      onPick={(item) => fireAndForget(pick(item), 'agent-request-pick')}
      onAddNew={props.onAddNew}
      loadLogo={context.loadLogo}
    />
  );
}
