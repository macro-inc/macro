import type { ChangesSource } from '@app/features/changes/context/changes-context';
import {
  type Accessor,
  createContext,
  mergeProps,
  type ParentProps,
  useContext,
} from 'solid-js';
import { createPrThreadDisclosure } from '../primitives/create-pr-thread-disclosure';
import type { PrPageActions } from './pr-page-actions';
import type { PrPageReadModel } from './pr-page-read-model';

export type PrPageContext = {
  page: Accessor<PrPageReadModel | undefined>;
  actions: PrPageActions;
  changesSource: ChangesSource;
  /** Production account fence for asynchronous page navigation. */
  account?: Accessor<string | undefined>;
  /** Read lifecycle, independent of optional linked metadata. */
  status?: Accessor<'pending' | 'error' | 'success'>;
  retry?: () => void;
};

type PrPageValue = PrPageContext & {
  threadDisclosure: ReturnType<typeof createPrThreadDisclosure>;
};

const PrPageContextValue = createContext<PrPageValue>();

/** The route owns the adapters; descendants consume only this contract. */
export function PrPageProvider(props: ParentProps<{ value: PrPageContext }>) {
  const threadDisclosure = createPrThreadDisclosure(() =>
    JSON.stringify([props.value.account?.(), props.value.page()?.id])
  );
  const value = mergeProps(() => props.value, { threadDisclosure });
  return (
    <PrPageContextValue.Provider value={value}>
      {props.children}
    </PrPageContextValue.Provider>
  );
}

export function usePrPage(): PrPageValue {
  const value = useContext(PrPageContextValue);
  if (!value) throw new Error('PrPageProvider is required');
  return value;
}

export function usePrPageRead(): Accessor<PrPageReadModel | undefined> {
  return usePrPage().page;
}

export function usePrPageActions(): PrPageActions {
  return usePrPage().actions;
}
