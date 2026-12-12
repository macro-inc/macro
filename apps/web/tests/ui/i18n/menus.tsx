import '@fontsource-variable/inter';
import '../../../src/index.css';
import { ViewShell } from '@app/components/view-shell';
import { MenuItem } from '@core/component/ContextMenu';
import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { UserContextProvider } from '@core/context/user';
import PencilIcon from '@phosphor/pencil-simple.svg';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { Dropdown } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  type ProjectsContext,
  ProjectsProvider,
} from '../../../src/features/projects/context/projects-context';
import { ProjectListHeader } from '../../../src/features/projects/project-row';
import { SettingsSidebar } from '../../../src/features/settings/components/settings-sidebar';
import { LanguageSettings } from '../../../src/features/settings/LanguageSettings';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';
import type { TranslationKey } from '../../../src/lib/i18n/dictionary';
import { setInterfaceLanguage, t } from '../../../src/lib/i18n/i18n';
import { isLanguage } from '../../../src/lib/i18n/languages';
import en from '../../../src/lib/i18n/locales/en';
import { authKeys } from '../../../src/lib/queries/auth/keys';
import { teamKeys } from '../../../src/lib/queries/team/keys';

/**
 * Menus rendered with the production primitives and content widths, in the
 * language from `?lang=`, so long translations and CJK text can be checked
 * for clipping without a signed-in app.
 */
const MENUS: {
  title: string;
  contentClass: string;
  keys: TranslationKey[];
}[] = [
  {
    title: 'Entity actions',
    contentClass:
      'min-w-64 max-w-[min(22rem,calc(100vw-1rem))] text-xs text-ink-muted',
    keys: [
      'entityActions.markDone',
      'entityActions.markNotDone',
      'entityActions.markUnread',
      'entityActions.openInNewSplit',
      'entityActions.rename',
      'entityActions.setChannelPicture',
      'entityActions.removeChannelPicture',
      'entityActions.unfavorite',
      'entityActions.muteNotifications',
      'entityActions.unmuteNotifications',
      'entityActions.remindMe',
      'entityActions.addTag',
      'entityActions.addToProject',
      'entityActions.moveToFolder',
      'entityActions.removeFromFolder',
      'entityActions.duplicate',
      'entityActions.copyLink',
      'entityActions.copyBranchName',
      'entityActions.copyId',
      'entityActions.share',
      'entityActions.senderToSignal',
      'entityActions.senderToNoise',
      'entityActions.blockSender',
      'entityActions.delete',
    ],
  },
  {
    title: 'Split header',
    contentClass: 'min-w-60 max-w-[min(22rem,calc(100vw-1rem))]',
    keys: [
      'splitMenu.newSplitLeft',
      'splitMenu.newSplitRight',
      'splitMenu.duplicateSplit',
      'splitMenu.swapSplitLeft',
      'splitMenu.swapSplitRight',
      'splitMenu.spotlightSplit',
      'splitMenu.minimizeSplit',
      'splitMenu.closeSplit',
      'splitMenu.closeOtherSplits',
      'splitMenu.resetSizes',
      'splitMenu.copyDebugInfo',
    ],
  },
  {
    title: 'List controls',
    contentClass: 'min-w-40',
    keys: [
      'viewMenus.layoutList',
      'viewMenus.layoutBoard',
      'viewMenus.layoutGantt',
      'viewMenus.sortLastViewed',
      'viewMenus.sortLastUpdated',
      'viewMenus.sortDateCreated',
      'viewMenus.clearFilters',
    ],
  },
  {
    title: 'More',
    contentClass: 'min-w-[14rem]',
    keys: ['nav.customizeSidebar', 'nav.moreOptions'],
  },
];

// Every label in the namespaces that render in context and dropdown menus, at
// the narrowest menu width, so a new or changed translation is checked without
// listing it above. Sentences (toasts, descriptions, placeholders) wrap or show
// elsewhere and are left out; the command menu and sidebars are wider.
const LABEL_NAMESPACES = [
  'channelLabels',
  'entityActions',
  'splitMenu',
  'viewMenus',
] as const satisfies (keyof typeof en)[];
const NOT_A_LABEL =
  /toast|description|tagline|placeholder|example|hint|tooltip|aria|error|failed/i;
// These keys lack a description/error suffix, but render outside menus: as
// wrapping paragraphs in project summaries, status banners, empty states,
// toasts and dialog titles, or in search fields and picker badges.
const PARAGRAPH_MESSAGES = new Set([
  'unsupportedCopy',
  'unsupportedProjectView',
  'emptyProjectTasks',
  'downloadStillProcessing',
  'emptyTaskView',
  'emptyTaskSearch',
  'leaveDraftTitle',
  'movePickerInsideMoving',
  'movePickerSearch',
  'noOptionsMatch',
  'propertyValuesUnavailable',
  'showDetailsUnseen',
  'teamMembersUnavailable',
]);
const LABEL_MENUS: (typeof MENUS)[number][] = LABEL_NAMESPACES.map(
  (namespace) => ({
    title: `All ${namespace}`,
    contentClass: 'min-w-56 max-w-[22rem] text-xs text-ink-muted',
    keys: Object.keys(en[namespace])
      .filter(
        (message) =>
          !NOT_A_LABEL.test(message) && !PARAGRAPH_MESSAGES.has(message)
      )
      .map((message) => `${namespace}.${message}` as TranslationKey),
  })
);

/** Fills placeholders so labels show a real form and width. */
const SAMPLE_VALUES = {
  count: 12,
  query: 'Design',
  start: 'Dec 1',
  end: 'Dec 12',
};

function Menu(props: (typeof MENUS)[number]) {
  return (
    <div
      class="w-[23rem] shrink-0"
      style={{ height: `${props.keys.length * 2.1 + 4}rem` }}
      data-menu={props.title}
    >
      <Dropdown open modal={false} placement="bottom-start">
        <Dropdown.Trigger>{props.title}</Dropdown.Trigger>
        <Dropdown.Content class={props.contentClass} portalScope="local">
          <For each={props.keys}>
            {(key) => (
              <MenuItem icon={PencilIcon} text={t(key, SAMPLE_VALUES)} />
            )}
          </For>
        </Dropdown.Content>
      </Dropdown>
    </div>
  );
}

const OWNER = 'macro|owner@acme.test';

/** The Projects list's header at desktop width, its Updated column sized as the list sizes it. */
function ProjectsHeader() {
  const [updatedWidth, setUpdatedWidth] = createSignal<number>();
  const unused = (): never => {
    throw new Error('Unused capability');
  };
  const context: ProjectsContext = {
    userId: () => OWNER,
    createCollectionSource: unused,
    createProjectSource: unused,
    createProjectIdentitySource: unused,
    createPropertyDefinitionsSource: unused,
    createCommands: unused,
  };
  return (
    <ProjectsProvider context={context}>
      <div
        class="@container/u-list w-[64rem] bg-panel px-3"
        data-surface="projects-header"
        style={{
          '--task-updated-header-width':
            updatedWidth() === undefined ? undefined : `${updatedWidth()}px`,
        }}
      >
        <ProjectListHeader
          onSortUpdated={() => {}}
          updatedSelected
          onTimestampWidthChange={setUpdatedWidth}
        />
      </div>
    </ProjectsProvider>
  );
}

/**
 * Filter rows whose names truncate, beside the Only button and, on the row
 * that is the only one selected, the All button, at a narrow submenu width.
 */
function MultiSelectRows() {
  const name = 'Quarterly planning review for the whole design team';
  return (
    <div class="h-32 w-[23rem] shrink-0">
      <Dropdown open modal={false} placement="bottom-start">
        <Dropdown.Trigger>Filter</Dropdown.Trigger>
        <Dropdown.Content class="w-56" portalScope="local">
          <For each={[t('viewMenus.only'), t('viewMenus.all')]}>
            {(onlyLabel) => (
              <Dropdown.MultiSelectItem
                label={name}
                checked
                onChange={() => {}}
                onOnly={() => {}}
                onlyLabel={onlyLabel}
              >
                <span class="flex-1 truncate" data-user-text>
                  {name}
                </span>
              </Dropdown.MultiSelectItem>
            )}
          </For>
        </Dropdown.Content>
      </Dropdown>
    </div>
  );
}

function Fixture() {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity, retry: false } },
  });
  queryClient.setQueryData(authKeys.userLanguage.queryKey, { language: null });
  // A signed-in team owner, so the team language dropdown is enabled.
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: OWNER,
    email: 'owner@acme.test',
    permissions: [],
  });
  queryClient.setQueryData(teamKeys.currentTeam.queryKey, {
    team: { id: 'team', name: 'Acme', language: 'de' },
    members: [{ user_id: OWNER, role: 'owner' }],
  });
  const groups = SETTINGS_TAB_GROUPS.filter(
    (group) => !group.items.some((item) => item.tab === 'Admin')
  );
  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <div class="h-[60rem] w-full bg-panel p-6 text-ink">
          <ViewShell.Root
            asidePinned
            aside={{ width: 240, min: 240, max: 240 }}
          >
            <ViewShell.Aside data-surface="settings-sidebar">
              <SettingsSidebar
                groups={groups}
                results={[]}
                searchable
                searchQuery=""
                onSearchQueryChange={() => {}}
                isItemActive={(tab) => tab === 'Appearance'}
                onSelect={() => {}}
                onSelectResult={() => {}}
              />
            </ViewShell.Aside>
            <ViewShell.Main class="pl-6">
              <div class="flex flex-1 flex-col gap-6">
                <div class="flex flex-col flex-wrap content-start gap-x-4 h-[56rem]">
                  <For each={MENUS}>{(menu) => <Menu {...menu} />}</For>
                  <div
                    class="@container w-[36rem]"
                    data-surface="language-settings"
                  >
                    <LanguageSettings />
                  </div>
                </div>
              </div>
            </ViewShell.Main>
          </ViewShell.Root>
        </div>
        <div class="flex flex-wrap items-start gap-4 bg-panel p-6">
          <For each={LABEL_MENUS}>{(menu) => <Menu {...menu} />}</For>
        </div>
        <div class="flex flex-wrap items-start gap-4 bg-panel p-6">
          <MultiSelectRows />
          <ProjectsHeader />
        </div>
        <Show
          when={
            document.documentElement.lang === 'en' ||
            t('settingsLanguage.sectionTitle') !== 'Language'
          }
        >
          <span data-translation-ready />
        </Show>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
const requested = new URLSearchParams(location.search).get('lang');
setInterfaceLanguage(isLanguage(requested) ? requested : 'en');
const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
