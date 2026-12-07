import { useSoupViewHotkeys } from '@app/features/next-soup/soup-view/use-soup-view-hotkeys';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import type { NotificationSource } from '@notifications';
import { createSignal, type ParentProps } from 'solid-js';

type SoupHotkeys = Parameters<typeof useSoupViewHotkeys>[0];

export const [openedRow, setOpenedRow] = createSignal('');

function SoupListKeys(props: ParentProps<{ scopeId: string }>) {
  useSoupViewHotkeys({
    scopeId: props.scopeId,
    soup: {
      navigate: { toFirst: () => undefined },
      selection: { count: () => 0 },
      focus: {
        row: () => ({ getIsGrouped: () => false, getIsLoadMore: () => false }),
        item: () => ({ type: 'crm_company', id: 'company-a' }),
      },
    } as unknown as SoupHotkeys['soup'],
    splitHandle: {
      content: () => ({ id: 'companies' }),
      isSpotLight: () => false,
    } as unknown as SoupHotkeys['splitHandle'],
    virtualizerHandle: () => undefined,
    currentView: () => 'companies',
    fetchNextGroupPage: async () => {},
    onOpenEntity: (entity) => {
      setOpenedRow(entity.id);
      return true;
    },
    rows: () =>
      document.querySelector<HTMLElement>(
        '[role="grid"][aria-label="Companies"]'
      ) ?? undefined,
    bringKeyboardIn: () => {},
  });
  return props.children;
}

function Split(props: ParentProps) {
  useHotKeyRoot();
  const [attachSplit, scopeId] = useHotkeyDOMScope('split');
  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="flex min-h-0 flex-1 flex-col"
    >
      <div ref={attachSplit} class="flex min-h-0 flex-1 flex-col">
        <SoupListKeys scopeId={scopeId}>{props.children}</SoupListKeys>
      </div>
    </div>
  );
}

/**
 * The fixture as the app's split holds it: over the hotkey engine, with the
 * Soup list's own keys and a company highlighted, as the Companies list
 * registers them on the whole split.
 */
export function WithSoupListKeys(props: ParentProps) {
  return (
    <AnalyticsContextProvider>
      <GlobalAppStateProvider
        notificationSource={{} as NotificationSource}
        blockOrchestrator={{} as BlockOrchestrator}
      >
        <Split>{props.children}</Split>
      </GlobalAppStateProvider>
    </AnalyticsContextProvider>
  );
}
