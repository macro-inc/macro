import { useDevtoolsAllowed } from '@app/features/devtools/primitives/allowed';
import { t } from '@app/lib/i18n';
import settingsNavMessages from '@app/lib/i18n/locales/en/settings-nav';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import BugIcon from '@icon/system/regular/bug.svg';
import BuildingsIcon from '@icon/system/regular/buildings.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import RoutineIcon from '@icon/system/regular/clock-clockwise.svg';
import CpuIcon from '@icon/system/regular/cpu.svg';
import CreditCardIcon from '@icon/system/regular/credit-card.svg';
import DesktopIcon from '@icon/system/regular/desktop.svg';
import MobileIcon from '@icon/system/regular/device-mobile-speaker.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import EmailIcon from '@icon/system/regular/envelope-simple.svg';
import GaugeIcon from '@icon/system/regular/gauge.svg';
import HardDrivesIcon from '@icon/system/regular/hard-drives.svg';
import KeyIcon from '@icon/system/regular/key.svg';
import KeyboardIcon from '@icon/system/regular/keyboard.svg';
import TasksIcon from '@icon/system/regular/list-checks.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import PlugIcon from '@icon/system/regular/plug.svg';
import BotIcon from '@icon/system/regular/robot.svg';
import AgentIcon from '@icon/system/regular/sparkle.svg';
import SwatchesIcon from '@icon/system/regular/swatches.svg';
import TagIcon from '@icon/system/regular/tag-simple.svg';
import UserIconPhosphor from '@icon/system/regular/user.svg';
import UserGearIcon from '@icon/system/regular/user-gear.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import UsersThreeIcon from '@icon/system/regular/users-three.svg';
import { type Component, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import { useHasPermission } from '../context/user';
import { isMobile } from '../mobile/isMobile';
import { isNativeMobilePlatform } from '../mobile/isNativeMobilePlatform';
import { isTouchDevice } from '../mobile/isTouchDevice';
import { getPlatform, isPlatform } from '../util/platform';
import { DEV_MODE_ENV, ENABLE_EMAIL } from './featureFlags';
import { PERMISSION_IDS } from './permissions';
import type { SettingsTab } from './SettingsState';

export type SettingsTabItem = {
  tab: SettingsTab;
  /** Shown in the interface language. */
  label: string;
  /**
   * The label in English. Search matches it as well as `label`, so English
   * terms find a tab whatever the interface language.
   */
  englishLabel: string;
  icon: Component<{ class?: string; triggerAnimation?: boolean }>;
  /**
   * Extra search terms for this tab. The label is always searched too.
   * Required on every nav item so the terms stay next to the tab they find.
   */
  keywords: readonly string[];
  /** Findable from search, but not a standing row in the settings nav. */
  searchOnly?: boolean;
};

/**
 * Whether `group` is the team group, whose nav label gets the team's name
 * (`Team · Macro`). Matched by its General tab, since the label is translated.
 */
export function isTeamSettingsGroup(group: SettingsTabGroup): boolean {
  return group.items.some((item) => item.tab === 'Team');
}

export type SettingsTabGroup = {
  id: string;
  /** Shown in the interface language. */
  label: string;
  items: SettingsTabItem[];
};

/** A settings nav message that is plain text, not a plural. */
type SettingsNavMessage = {
  [K in keyof typeof settingsNavMessages]: (typeof settingsNavMessages)[K] extends string
    ? K
    : never;
}[keyof typeof settingsNavMessages];

/**
 * A nav item whose label reads `t` on every access, so it follows the
 * interface language. Copy items by reference, never by spreading.
 */
function tabItem(
  labelKey: SettingsNavMessage,
  item: Omit<SettingsTabItem, 'label' | 'englishLabel'>
): SettingsTabItem {
  return {
    ...item,
    englishLabel: settingsNavMessages[labelKey],
    get label() {
      return t(`settingsNav.${labelKey}`);
    },
  };
}

/** The native app page is named for the app it describes. */
function nativeAppLabelKey(): SettingsNavMessage {
  return match(getPlatform())
    .with('ios', () => 'tabIosApp' as const)
    .with('android', () => 'tabAndroidApp' as const)
    .with('desktop', 'web', () => 'tabDesktopApp' as const)
    .exhaustive();
}

/**
 * The installed app's version, build dates and updates. Its label and icon
 * follow the platform, so they are getters like `tabItem`'s label.
 */
export const NATIVE_APP_TAB_ITEM: SettingsTabItem = {
  tab: 'Native App',
  keywords: [
    'about',
    'version',
    'build',
    'bundle',
    'update',
    'upgrade',
    'ota',
    'release',
    'restart',
  ],
  get icon() {
    return isPlatform('desktop') ? DesktopIcon : MobileIcon;
  },
  get label() {
    return t(`settingsNav.${nativeAppLabelKey()}`);
  },
  get englishLabel() {
    return settingsNavMessages[nativeAppLabelKey()];
  },
};

/**
 * Single source of truth for the settings categories: ordering, labels, icons
 * and grouping. Consumed by the settings panel's side nav (and bottom tabs) and
 * the app sidebar's settings dropdown. Group ids retain desktop sidebar ordering
 * across translations and availability changes; `flatTabs` keeps the default order.
 * Your own account comes first, then your team, then the per-block settings.
 *
 * Presentation-free and hook-free: gating lives in {@link useSettingsTabAvailable}.
 * Search keywords live on each item so the nav and the settings search share
 * one definition.
 */
export const SETTINGS_TAB_GROUPS: SettingsTabGroup[] = [
  {
    id: 'personal',
    get label() {
      return t('settingsNav.groupPersonal');
    },
    items: [
      tabItem('tabAccount', {
        tab: 'Account',
        icon: UserIconPhosphor,
        keywords: ['profile', 'user', 'email', 'name'],
      }),
      tabItem('tabAppearance', {
        tab: 'Appearance',
        icon: SwatchesIcon,
        keywords: ['theme', 'dark', 'light', 'color'],
      }),
      tabItem('tabNotifications', {
        tab: 'Notifications',
        icon: BellIcon,
        keywords: ['alerts', 'email', 'sound'],
      }),
      tabItem('tabShortcuts', {
        tab: 'Shortcuts',
        icon: KeyboardIcon,
        keywords: ['keyboard', 'hotkey', 'keybinding'],
      }),
      tabItem('tabUsage', {
        tab: 'Usage',
        icon: GaugeIcon,
        keywords: ['ai', 'limit', 'credits', 'reload', 'usage'],
      }),
      tabItem('tabBilling', {
        tab: 'Billing',
        icon: CreditCardIcon,
        keywords: ['payment', 'subscription', 'invoice', 'plan'],
      }),
      tabItem('tabDownloads', {
        tab: 'Downloads',
        icon: DownloadIcon,
        keywords: [
          'download',
          'install',
          'desktop',
          'mac',
          'macos',
          'linux',
          'mobile',
          'phone',
          'ios',
          'android',
          'app',
        ],
      }),
      NATIVE_APP_TAB_ITEM,
    ],
  },
  {
    id: 'team',
    get label() {
      return t('settingsNav.groupTeam');
    },
    items: [
      tabItem('tabTeamGeneral', {
        tab: 'Team',
        icon: UsersThreeIcon,
        keywords: ['team', 'workspace', 'organization', 'name', 'slug'],
      }),
      tabItem('tabTeamMembers', {
        tab: 'Team Members',
        icon: UsersIcon,
        keywords: [
          'team',
          'invite',
          'people',
          'users',
          'teammates',
          'roles',
          'seats',
        ],
      }),
    ],
  },
  {
    id: 'blocks',
    get label() {
      return t('settingsNav.groupBlocks');
    },
    items: [
      tabItem('tabEmail', {
        tab: 'Email',
        icon: EmailIcon,
        keywords: ['gmail', 'inbox', 'signature', 'sync'],
      }),
      tabItem('tabCalendar', {
        tab: 'Calendar',
        icon: CalendarIcon,
        keywords: ['google', 'accounts', 'visibility', 'colors'],
      }),
      tabItem('tabCalls', {
        tab: 'Calls',
        icon: PhoneIcon,
        keywords: ['call', 'meeting', 'recording', 'record', 'transcript'],
      }),
      tabItem('tabTasks', {
        tab: 'Tasks',
        icon: TasksIcon,
        keywords: ['task', 'status', 'completion', 'blocked', 'dependencies'],
      }),
      tabItem('tabAgents', {
        tab: 'Agents',
        icon: AgentIcon,
        keywords: ['ai', 'assistant', 'bot'],
      }),
      tabItem('tabRoutines', {
        tab: 'Routines',
        icon: RoutineIcon,
        keywords: ['automation', 'schedule', 'scheduled', 'recurring'],
      }),
      tabItem('tabCrm', {
        tab: 'CRM',
        icon: BuildingsIcon,
        keywords: ['contacts', 'customers', 'deals'],
      }),
    ],
  },
  {
    id: 'workspace',
    get label() {
      return t('settingsNav.groupWorkspace');
    },
    items: [
      tabItem('tabTags', {
        tab: 'Tags',
        icon: TagIcon,
        keywords: ['label', 'category'],
      }),
      tabItem('tabIntegrations', {
        tab: 'Connected',
        icon: CpuIcon,
        keywords: [
          'integrations',
          'apps',
          'connections',
          'agent',
          'tools',
          'mcp',
          'slack',
          'github',
          'import',
        ],
      }),
    ],
  },
  {
    id: 'developer',
    get label() {
      return t('settingsNav.groupDeveloper');
    },
    items: [
      tabItem('tabRuntimes', {
        tab: 'Harness',
        icon: HardDrivesIcon,
        keywords: [
          'cursor',
          'harness',
          'runtime',
          'machine',
          'computer',
          'credential',
          'api key',
        ],
      }),
      tabItem('tabMcpServer', {
        tab: 'Agent',
        icon: PlugIcon,
        keywords: ['mcp', 'server', 'protocol'],
      }),
      tabItem('tabApiKeys', {
        tab: 'API Keys',
        icon: KeyIcon,
        keywords: ['api', 'key', 'token', 'authentication'],
      }),
      tabItem('tabAccountManagers', {
        tab: 'Account Managers',
        icon: UserGearIcon,
        keywords: ['agent', 'manager', 'token', 'revoke', 'access'],
      }),
      tabItem('tabBots', {
        tab: 'Bots',
        icon: BotIcon,
        keywords: ['routine', 'bot'],
      }),
    ],
  },
  {
    id: 'admin',
    get label() {
      return t('settingsNav.groupAdmin');
    },
    items: [tabItem('tabDebug', { tab: 'Admin', icon: BugIcon, keywords: [] })],
  },
];

/**
 * URL slugs for each settings tab, used to build the settings page path
 * (`/settings/<slug>`, and the `settings/<slug>` pair when docked in a split).
 * Kept separate from labels so we can rename a tab's UI label without breaking
 * existing/bookmarked URLs.
 */
const SETTINGS_TAB_SLUGS: Record<SettingsTab, string> = {
  Account: 'account',
  'API Keys': 'api-keys',
  'Account Managers': 'account-managers',
  Notifications: 'notifications',
  Usage: 'usage',
  Billing: 'billing',
  Subscription: 'subscription',
  Organization: 'organization',
  Appearance: 'appearance',
  Mobile: 'mobile',
  'AI Memory': 'ai-memory',
  Inbox: 'inbox',
  Shortcuts: 'shortcuts',
  Downloads: 'downloads',
  'Native App': 'app',
  Agent: 'mcp-server',
  Agents: 'agents',
  Routines: 'routines',
  Harness: 'runtimes',
  Bots: 'bots',
  Team: 'team',
  'Team Members': 'team-members',
  Calendar: 'calendar',
  Calls: 'calls',
  Tasks: 'tasks',
  Tags: 'tags',
  CRM: 'crm',
  Connected: 'connections',
  Email: 'email',
  GitHub: 'github',
  Admin: 'admin',
};

const SETTINGS_SLUG_TO_TAB = new Map<string, SettingsTab>(
  (Object.entries(SETTINGS_TAB_SLUGS) as [SettingsTab, string][]).map(
    ([tab, slug]) => [slug, tab]
  )
);

// Preserve daemon pairing links and bookmarks from before the rename.
SETTINGS_SLUG_TO_TAB.set('harness', 'Harness');
SETTINGS_SLUG_TO_TAB.set('connections', 'Connected');
SETTINGS_SLUG_TO_TAB.set('agent-connections', 'Connected');
// Team connections (Slack export, GitHub App) moved into Integrations.
SETTINGS_SLUG_TO_TAB.set('team-connections', 'Connected');

/**
 * The old Mobile App and Desktop App pages: their installed-version details
 * live on the native app page, and their downloads on Downloads.
 */
const LEGACY_APP_SLUGS = new Set(['mobile-app', 'desktop-app']);

/** The URL slug for a settings tab (e.g. `Connected` → `connections`). */
export const settingsTabToSlug = (tab: SettingsTab): string =>
  SETTINGS_TAB_SLUGS[tab];

/** Resolve a URL slug back to its settings tab, or `undefined` if unknown. */
export const settingsSlugToTab = (
  slug: string | null | undefined
): SettingsTab | undefined => {
  if (!slug) return undefined;
  if (LEGACY_APP_SLUGS.has(slug)) {
    return isPlatform('web') ? 'Downloads' : 'Native App';
  }
  return SETTINGS_SLUG_TO_TAB.get(slug);
};

/**
 * Returns a predicate gating which settings tabs are available given feature
 * flags and platform. This is the single gate that the settings panel and the
 * app sidebar both rely on — keep tab rendering guarded by it so we never
 * surface a tab the panel won't render.
 */
export const useSettingsTabAvailable = () => {
  const hasAdminPanel = useHasPermission(PERMISSION_IDS.WRITE_ADMIN_PANEL);
  const devtoolsAllowed = useDevtoolsAllowed();

  return (tab: SettingsTab): boolean => {
    switch (tab) {
      case 'Appearance':
      case 'Account':
      case 'Notifications':
      case 'Usage':
      case 'Billing':
        return true;
      case 'Email':
        return ENABLE_EMAIL;
      case 'Calendar':
      case 'Calls':
      case 'Tasks':
        return true;
      // Issuing and copying a key is desk work, and the mobile sheet has no
      // good place for a one-time secret.
      case 'API Keys':
        return !isMobile();
      // Cutting off a manager can't wait for a desktop.
      case 'Account Managers':
        return true;
      case 'Team':
      case 'Team Members':
      case 'Tags':
      case 'CRM':
        return true;
      case 'Connected':
        return true;
      case 'Shortcuts':
        return !isTouchDevice();
      // Phones, tablets and the mobile apps have no Downloads page: the
      // desktop installers don't run there, and a phone can't scan its own
      // screen.
      case 'Downloads':
        return !isNativeMobilePlatform() && !isTouchDevice();
      // Only an installed app has a version, build and updates of its own.
      case 'Native App':
        return !isPlatform('web');
      case 'Agent':
        return !isNativeMobilePlatform();
      case 'Harness':
      case 'Agents':
        return true;
      // Touch hides the Agents sidebar that lists Routines on desktop, so
      // phones and tablets reach the list here, beside Agents.
      case 'Routines':
        return isTouchDevice();
      case 'Bots':
        return true;
      case 'Mobile':
        return isNativeMobilePlatform() && DEV_MODE_ENV;
      // The Debug page is where devtools opens from.
      case 'Admin':
        return hasAdminPanel() || devtoolsAllowed();
      default:
        return false;
    }
  };
};

/**
 * Reactive view of the settings tabs: groups filtered to the currently
 * available tabs (empty groups dropped), plus a flattened ordered list for
 * keyboard navigation and the mobile bottom tabs.
 */
export const useSettingsTabs = () => {
  const isAvailable = useSettingsTabAvailable();

  // Labels are getters that follow the interface language; keep them live
  // rather than copying the current text into the filtered groups.
  const searchGroups = createMemo<SettingsTabGroup[]>(() =>
    SETTINGS_TAB_GROUPS.map((group) => ({
      id: group.id,
      get label() {
        return group.label;
      },
      items: group.items.filter((item) => isAvailable(item.tab)),
    })).filter((group) => group.items.length > 0)
  );

  const groups = createMemo<SettingsTabGroup[]>(() =>
    searchGroups()
      .map((group) => ({
        id: group.id,
        get label() {
          return group.label;
        },
        items: group.items.filter((item) => !item.searchOnly),
      }))
      .filter((group) => group.items.length > 0)
  );

  const flatTabs = createMemo<SettingsTabItem[]>(() =>
    groups().flatMap((group) => group.items)
  );

  return { groups, searchGroups, flatTabs, isAvailable };
};
