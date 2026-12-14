import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig, type PluginOption } from 'vite';
import { createAppViteConfig } from '../../vite.base';
import { fakeFlagPig } from '../flagpig-fake';

const directory = fileURLToPath(new URL('.', import.meta.url));
const port = Number(process.env.FUNCTIONAL_TEST_PORT ?? 4191);

/** This bundle ships nowhere, so the production size limits don't apply. */
const SHIPPING_CHECKS = [
  'posthog-source-map-limit',
  'cloudfront-compression-limit',
];
const withoutShippingChecks = (plugins: PluginOption[] = []) =>
  plugins
    .flat()
    .filter(
      (plugin) =>
        !(
          plugin &&
          typeof plugin === 'object' &&
          'name' in plugin &&
          SHIPPING_CHECKS.includes(plugin.name)
        )
    );

export default defineConfig(async (environment) => {
  const app = await createAppViteConfig()(environment);
  return {
    ...app,
    base: '/',
    plugins: [...withoutShippingChecks(app.plugins), fakeFlagPig()],
    worker: {
      ...app.worker,
      plugins: () => withoutShippingChecks(app.worker?.plugins?.()),
    },
    cacheDir: 'node_modules/.vite-functional',
    build: {
      ...app.build,
      // node_modules keeps the bundle out of git, tsc and Biome.
      outDir: resolve(directory, '../../node_modules/.functional-dist'),
      minify: false,
      sourcemap: false,
      rolldownOptions: {
        input: {
          buttonGroupFocus: resolve(directory, 'button-group-focus/index.html'),
          crmMultiInbox: resolve(directory, 'crm-multi-inbox/index.html'),
          entityPickerKeys: resolve(directory, 'entity-picker-keys/index.html'),
          menuBase: resolve(directory, 'menu-base/index.html'),
          calendarComposerTimes: resolve(
            directory,
            'calendar-composer-times/index.html'
          ),
          crmListArchive: resolve(directory, 'crm-list-archive/index.html'),
          crmListSort: resolve(directory, 'crm-list-sort/index.html'),
          databaseCellSaving: resolve(
            directory,
            'database-cell-saving/index.html'
          ),
          databaseBoardNames: resolve(
            directory,
            'database-board-names/index.html'
          ),
          databaseBoardMoveTap: resolve(
            directory,
            'database-board-move-tap/index.html'
          ),
          databaseEntityCellTab: resolve(
            directory,
            'database-entity-cell-tab/index.html'
          ),
          databaseRequiredColumn: resolve(
            directory,
            'database-required-column/index.html'
          ),
          crmPhonePicker: resolve(directory, 'crm-phone-picker/index.html'),
          crmRoleLinkedin: resolve(directory, 'crm-role-linkedin/index.html'),
          crmEmailPrivacy: resolve(directory, 'crm-email-privacy/index.html'),
          crmSharedMailboxes: resolve(
            directory,
            'crm-shared-mailboxes/index.html'
          ),
          crmCreateFocus: resolve(directory, 'crm-create-focus/index.html'),
          crmDefaultCurrency: resolve(
            directory,
            'crm-default-currency/index.html'
          ),
          emailDraftReply: resolve(directory, 'email-draft-reply/index.html'),
          emailLabels: resolve(directory, 'email-labels/index.html'),
          eventMentionKeys: resolve(directory, 'event-mention-keys/index.html'),
          crmContactEmail: resolve(directory, 'crm-contact-email/index.html'),
          crmRecordUnavailable: resolve(
            directory,
            'crm-record-unavailable/index.html'
          ),
          mailCache: resolve(directory, 'mail-cache/index.html'),
          pipelineActionsFocus: resolve(
            directory,
            'pipeline-actions-focus/index.html'
          ),
          pipelineAssigneePicker: resolve(
            directory,
            'pipeline-assignee-picker/index.html'
          ),
          pipelineViewSettings: resolve(
            directory,
            'pipeline-view-settings/index.html'
          ),
          optimisticMutations: resolve(
            directory,
            'optimistic-mutations/index.html'
          ),
          passwordsDetailLayout: resolve(
            directory,
            'passwords-detail-layout/index.html'
          ),
          phoneMonthFocus: resolve(directory, 'phone-month-focus/index.html'),
          outlookTeamsFocus: resolve(
            directory,
            'outlook-teams-focus/index.html'
          ),
          whatsappLinked: resolve(directory, 'whatsapp-linked/index.html'),
          moveToFolder: resolve(directory, 'move-to-folder/index.html'),
          prPageLarge: resolve(directory, 'pr-page-large/index.html'),
          changesPaneLarge: resolve(directory, 'changes-pane-large/index.html'),
          channelOpenLarge: resolve(directory, 'channel-open-large/index.html'),
          settingsNavigation: resolve(
            directory,
            'settings-navigation/index.html'
          ),
          sectionChannelsPicker: resolve(
            directory,
            'section-channels-picker/index.html'
          ),
          settingsSearchTarget: resolve(
            directory,
            'settings-search-target/index.html'
          ),
          settingsNarrowLayout: resolve(
            directory,
            'settings-narrow-layout/index.html'
          ),
          taskStatusSettings: resolve(
            directory,
            'task-status-settings/index.html'
          ),
          taskTree: resolve(directory, 'task-tree/index.html'),
        },
      },
    },
    server: {
      host: '127.0.0.1',
      port,
      strictPort: true,
      hmr: false,
    },
    preview: {
      host: '127.0.0.1',
      port,
      strictPort: true,
    },
  };
});
