import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { type PrRef, parseGithubPrUrl } from '../util/prKey';

type StackItem = NonNullable<PrPageReadModel['stack']>['items'][number];

/** Resolve provider-only rows on demand; never navigate after a newer intent or account change. */
export function createPrStackNavigation(options: {
  page: Accessor<Pick<PrPageReadModel, 'id' | 'prRef'>>;
  account: Accessor<string | undefined>;
  resolve: (ref: PrRef) => Promise<string | undefined>;
  open: (id: string, newSplit: boolean) => void;
  unavailable: () => void;
}) {
  const [opening, setOpening] = createSignal<string>();
  let active = true;
  let request = 0;
  onCleanup(() => {
    active = false;
  });

  const open = async (item: StackItem, newSplit = false) => {
    if (!active) return;
    const generation = ++request;
    const page = options.page();
    const account = options.account();
    const current = () =>
      active &&
      generation === request &&
      page.id === options.page().id &&
      account === options.account();
    let id =
      item.macroPrId ?? (item.id.startsWith('provider:') ? undefined : item.id);
    setOpening(undefined);
    if (!id && !account) {
      options.unavailable();
      return;
    }
    if (!id) {
      const ref =
        parseGithubPrUrl(item.url ?? '') ??
        (item.number ? { ...page.prRef, number: item.number } : undefined);
      setOpening(item.id);
      try {
        id = ref ? await options.resolve(ref) : undefined;
      } catch {
        if (current()) options.unavailable();
        return;
      } finally {
        if (active && generation === request) setOpening(undefined);
      }
    }
    if (!current()) return;
    if (id) options.open(id, newSplit);
    else options.unavailable();
  };
  return { opening, open };
}
