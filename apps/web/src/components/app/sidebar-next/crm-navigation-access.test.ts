import { createRoot, createSignal } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import { useMobileDockViews } from '../mobile/mobile-dock-views';
import { customizableNavItems } from './nav-items';
import { useNavItemGates } from './use-nav-item-gates';

const state = vi.hoisted(() => ({
  allowed: (): boolean => true,
  shared: (): boolean => false,
  readFor: [] as (string | undefined)[],
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => state.allowed(),
}));
vi.mock('@app/features/crm/queries/pipelines', () => ({
  useHasPipelines: (teamId: () => string | undefined) => () => {
    const team = teamId();
    state.readFor.push(team);
    return team !== undefined && state.shared();
  },
}));
vi.mock('@app/features/activity/use-activity-feed-flag', () => ({
  useActivityFeedFlag: () => () => true,
}));
vi.mock(
  '@app/features/notifications-inbox/use-unified-notifications-flag',
  () => ({ useUnifiedNotificationsFlag: () => () => true })
);
vi.mock('@app/features/suggestions/use-suggestions-flag', () => ({
  useSuggestionsFlag: () => () => true,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    data: { team: { id: 'team' } },
  }),
}));
vi.mock('./use-sidebar-prefs', () => ({
  useSidebarPrefs: () => ({ prefs: () => ({ hidden: new Set(), order: [] }) }),
}));

beforeEach(() => {
  state.allowed = () => true;
  state.shared = () => false;
  state.readFor = [];
});

function offersCustomers() {
  const gates = useNavItemGates();
  const mobile = useMobileDockViews();
  return {
    desktop: () =>
      customizableNavItems(gates()).some((item) => item.id === 'companies'),
    phone: () => mobile().some((item) => item.id === 'companies'),
  };
}

it('reactively removes CRM from desktop navigation and the phone dock for a denied member without a shared pipeline', () => {
  createRoot((dispose) => {
    const [allowed, setAllowed] = createSignal(true);
    state.allowed = allowed;
    const gates = useNavItemGates();
    const mobile = useMobileDockViews();
    expect(
      customizableNavItems(gates()).some((item) => item.id === 'companies')
    ).toBe(true);
    expect(mobile().some((item) => item.id === 'companies')).toBe(true);
    setAllowed(false);
    expect(
      customizableNavItems(gates()).some((item) => item.id === 'companies')
    ).toBe(false);
    expect(mobile().some((item) => item.id === 'companies')).toBe(false);
    expect(mobile().some((item) => item.id === 'calendar')).toBe(true);
    setAllowed(true);
    expect(
      customizableNavItems(gates()).some((item) => item.id === 'companies')
    ).toBe(true);
    dispose();
  });
});

it('keeps Customers for a denied member while a pipeline is shared with them', () => {
  createRoot((dispose) => {
    const [allowed, setAllowed] = createSignal(true);
    const [shared, setShared] = createSignal(true);
    state.allowed = allowed;
    state.shared = shared;
    const customers = offersCustomers();
    expect(customers.desktop()).toBe(true);
    expect(customers.phone()).toBe(true);
    expect(state.readFor.every((team) => team === undefined)).toBe(true);

    setAllowed(false);
    expect(customers.desktop()).toBe(true);
    expect(customers.phone()).toBe(true);
    expect(state.readFor.at(-1)).toBe('team');

    setShared(false);
    expect(customers.desktop()).toBe(false);
    expect(customers.phone()).toBe(false);

    setShared(true);
    expect(customers.desktop()).toBe(true);
    expect(customers.phone()).toBe(true);

    setAllowed(true);
    setShared(false);
    expect(customers.desktop()).toBe(true);
    expect(customers.phone()).toBe(true);
    dispose();
  });
});
