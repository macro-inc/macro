import { describe, expect, it } from 'vitest';
import {
  customizableNavItems,
  defaultNavItem,
  moreMenuItems,
  type NavItemGates,
  orderNavItems,
  SIDEBAR_NEXT_NAV_ITEMS,
  visibleNavItems,
} from './nav-items';
import { railNavFitCount } from './rail-fit';
import { DEFAULT_HIDDEN_IDS, type SidebarPrefs } from './use-sidebar-prefs';

const defaultPrefs = (overrides: Partial<SidebarPrefs> = {}): SidebarPrefs => ({
  hidden: new Set(DEFAULT_HIDDEN_IDS),
  order: [],
  ...overrides,
});

const defaultGates = (overrides: Partial<NavItemGates> = {}): NavItemGates => ({
  showCustomers: true,
  showNotifications: true,
  showForYou: false,
  showCalls: true,
  showReviews: true,
  showActivity: true,
  showPasswords: false,
  showExternal: true,
  prefs: defaultPrefs(),
  ...overrides,
});

it('keeps reminders inside Email instead of offering a separate app', () => {
  const items = visibleNavItems(defaultGates());
  expect(items.some((item) => item.id === 'reminders')).toBe(false);
  expect(items.some((item) => item.id === 'mail')).toBe(true);
});

describe('sidebar visibility preferences', () => {
  it('hides calls and reviews from the rail by default', () => {
    const items = visibleNavItems(defaultGates());

    expect(items.some((item) => item.id === 'calls')).toBe(false);
    expect(items.some((item) => item.id === 'reviews')).toBe(false);
    expect(items.some((item) => item.id === 'home')).toBe(true);
    expect(items.some((item) => item.id === 'tasks')).toBe(true);
  });

  it('puts default-hidden items in the more menu', () => {
    const items = moreMenuItems(defaultGates());

    expect(items.map((item) => item.id)).toEqual([
      'calls',
      'reviews',
      'activity',
      'booking-links',
    ]);
  });

  it('starts Activity in More and keeps it absent when its flag is off', () => {
    expect(
      visibleNavItems(defaultGates()).some((item) => item.id === 'activity')
    ).toBe(false);
    expect(moreMenuItems(defaultGates())).toContainEqual(
      expect.objectContaining({ label: 'Activity', href: '/activity' })
    );

    const gates = defaultGates({
      showActivity: false,
      showPasswords: false,
      prefs: defaultPrefs({ hidden: new Set() }),
    });
    for (const items of [
      customizableNavItems(gates),
      visibleNavItems(gates),
      moreMenuItems(gates),
    ]) {
      expect(items.some((item) => item.id === 'activity')).toBe(false);
    }
  });

  it('shows an item on the rail when it is not hidden', () => {
    const items = visibleNavItems(
      defaultGates({
        prefs: defaultPrefs({ hidden: new Set(['reviews']) }),
      })
    );

    expect(items.find((item) => item.id === 'calls')).toMatchObject({
      label: 'Calls',
      href: '/calls',
    });
    expect(items.some((item) => item.id === 'reviews')).toBe(false);
  });

  it('hides Home like any other item and offers it in More', () => {
    const gates = defaultGates({
      prefs: defaultPrefs({ hidden: new Set(['home', 'tasks']) }),
    });

    expect(visibleNavItems(gates).some((item) => item.id === 'home')).toBe(
      false
    );
    expect(moreMenuItems(gates).map((item) => item.id)).toEqual([
      'home',
      'tasks',
    ]);
  });

  it('lists shown and hidden items in the customize menu', () => {
    const items = customizableNavItems(defaultGates());

    expect(items.some((item) => item.id === 'home')).toBe(true);
    expect(items.some((item) => item.id === 'calls')).toBe(true);
    expect(items.some((item) => item.id === 'reviews')).toBe(true);
  });

  it('offers Scheduling for customization and moves it between More and the rail', () => {
    expect(
      customizableNavItems(defaultGates()).find(
        (item) => item.id === 'booking-links'
      )
    ).toMatchObject({
      label: 'Scheduling',
      href: '/scheduling',
    });
    expect(
      visibleNavItems(defaultGates()).some(
        (item) => item.id === 'booking-links'
      )
    ).toBe(false);
    const gates = defaultGates({
      prefs: defaultPrefs({
        hidden: new Set(['calls', 'reviews']),
        order: ['booking-links', 'tasks'],
      }),
    });
    expect(
      visibleNavItems(gates)
        .map((item) => item.id)
        .slice(0, 3)
    ).toEqual(['home', 'booking-links', 'tasks']);
    expect(
      moreMenuItems(gates).some((item) => item.id === 'booking-links')
    ).toBe(false);
  });
});

describe('External', () => {
  it('shows External on the rail when WhatsApp linking is enabled', () => {
    expect(
      visibleNavItems(defaultGates()).some((item) => item.id === 'external')
    ).toBe(true);
  });

  it('keeps External absent everywhere when its feature flag is off', () => {
    for (const hidden of [new Set<string>(), new Set(['external'])]) {
      const gates = defaultGates({
        showExternal: false,
        prefs: defaultPrefs({ hidden }),
      });
      for (const items of [
        customizableNavItems(gates),
        visibleNavItems(gates),
        moreMenuItems(gates),
      ]) {
        expect(items.some((item) => item.id === 'external')).toBe(false);
      }
    }
  });
});

describe('orderNavItems', () => {
  it('puts Home where the person put it, with For you under it', () => {
    const ordered = orderNavItems(SIDEBAR_NEXT_NAV_ITEMS, [
      'tasks',
      'mail',
      'home',
      'documents',
    ]);

    expect(ordered.map((item) => item.id).slice(0, 5)).toEqual([
      'tasks',
      'mail',
      'home',
      'for-you',
      'documents',
    ]);
  });

  it('keeps Home first in an order without it, and For you where the person put it', () => {
    const ordered = orderNavItems(SIDEBAR_NEXT_NAV_ITEMS, ['tasks', 'for-you']);

    expect(ordered.map((item) => item.id).slice(0, 3)).toEqual([
      'home',
      'tasks',
      'for-you',
    ]);
  });
});

it('lists For you only when suggestions are on', () => {
  const hidden = visibleNavItems(defaultGates());
  const shown = visibleNavItems(defaultGates({ showForYou: true }));

  expect(hidden.some((item) => item.id === 'for-you')).toBe(false);
  expect(shown.map((item) => item.id).slice(0, 2)).toEqual(['home', 'for-you']);
});

describe('Passwords on the rail', () => {
  it('is absent for accounts without a team and sits between Calendar and Agents by default', () => {
    expect(
      visibleNavItems(defaultGates({ showPasswords: false })).map(
        (item) => item.id
      )
    ).not.toContain('passwords');
    const ids = visibleNavItems(defaultGates({ showPasswords: true })).map(
      (item) => item.id
    );
    expect(
      ids.slice(ids.indexOf('calendar'), ids.indexOf('calendar') + 3)
    ).toEqual(['calendar', 'passwords', 'agents']);
  });

  it('joins a saved order right after Calendar and keeps every other position', () => {
    const order = ['home', 'agents', 'mail', 'calendar', 'tasks', 'documents'];
    const ids = orderNavItems(SIDEBAR_NEXT_NAV_ITEMS, order).map(
      (item) => item.id
    );
    // For you keeps its place under Home in an order saved before it existed.
    expect(ids.slice(0, 8)).toEqual([
      'home',
      'for-you',
      'agents',
      'mail',
      'calendar',
      'passwords',
      'tasks',
      'documents',
    ]);
  });

  it('keeps a saved position the user chose for it', () => {
    const order = ['home', 'passwords', 'mail', 'calendar', 'agents'];
    const ids = orderNavItems(SIDEBAR_NEXT_NAV_ITEMS, order).map(
      (item) => item.id
    );
    expect(ids.filter((id) => id !== 'for-you').slice(0, 5)).toEqual(order);
  });
});

it('omits CRM from the rail, More, and customization for a denied member', () => {
  for (const hidden of [new Set<string>(), new Set(['companies'])]) {
    const gates = defaultGates({
      showCustomers: false,
      prefs: defaultPrefs({ hidden }),
    });
    for (const items of [
      visibleNavItems(gates),
      moreMenuItems(gates),
      customizableNavItems(gates),
    ]) {
      expect(items.some((item) => item.id === 'companies')).toBe(false);
    }
  }
  expect(
    customizableNavItems(defaultGates()).some((item) => item.id === 'companies')
  ).toBe(true);
});

describe('railNavFitCount', () => {
  it('counts only whole buttons, never one cut short', () => {
    // 16px padding + 9 buttons (360px) + 8 gaps (32px) = 408px.
    expect(railNavFitCount(408)).toBe(9);
    expect(railNavFitCount(407)).toBe(8);
    // The navs a 750px and a 700px window left: no sliver of a 10th or 9th.
    expect(railNavFitCount(432)).toBe(9);
    expect(railNavFitCount(384)).toBe(8);
  });

  it('fits nothing when there is no room', () => {
    expect(railNavFitCount(0)).toBe(0);
    expect(railNavFitCount(55)).toBe(0);
    expect(railNavFitCount(56)).toBe(1);
  });
});

describe('the default page', () => {
  const page = (
    prefs: Partial<SidebarPrefs>,
    gates: Partial<NavItemGates> = {}
  ) =>
    defaultNavItem(defaultGates({ ...gates, prefs: defaultPrefs(prefs) })).id;

  it('is Home until the person changes the sidebar', () => {
    expect(page({})).toBe('home');
  });

  it('is the top item shown on the rail', () => {
    expect(page({ order: ['mail', 'home'] })).toBe('mail');
    expect(page({ order: ['calls', 'mail', 'home'] })).toBe('mail');
    expect(page({ hidden: new Set(['home']) })).toBe('notifications');
  });

  it('skips an item the account does not have', () => {
    expect(
      page({ order: ['external', 'tasks', 'home'] }, { showExternal: false })
    ).toBe('tasks');
  });

  it('is Home when every item is hidden', () => {
    const everything = new Set(SIDEBAR_NEXT_NAV_ITEMS.map((item) => item.id));
    expect(page({ hidden: everything, order: ['mail'] })).toBe('home');
  });
});
