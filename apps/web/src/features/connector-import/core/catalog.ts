import { t } from '@app/lib/i18n';
import { integrationId } from '@core/connectors/integration-id';
import {
  enableAsanaImport,
  enableAttioImport,
  enableClickupImport,
  enableGoogleDriveImport,
  type RemoteFlag,
} from '@core/constant/featureFlags';
import IconAirtable from '@icon/import/airtable.svg';
import IconAsana from '@icon/import/asana.svg';
import IconBox from '@icon/import/box.svg';
import { ClickUpIcon } from '@icon/import/clickup-icon';
import IconClose from '@icon/import/close.svg';
import IconConfluence from '@icon/import/confluence.svg';
import IconDropbox from '@icon/import/dropbox.svg';
import IconGoogleDrive from '@icon/import/google-drive.svg';
import IconHubSpot from '@icon/import/hubspot.svg';
import IconJira from '@icon/import/jira.svg';
import IconMonday from '@icon/import/monday.svg';
import IconNotion from '@icon/import/notion.svg';
import IconOneDrive from '@icon/import/onedrive.svg';
import IconSalesforce from '@icon/import/salesforce.svg';
import IconTrello from '@icon/import/trello.svg';
import IconGithub from '@icon/mcp-github.svg';
import IconLinear from '@icon/mcp-linear.svg';
import IconSlack from '@icon/slack-color.svg';
import IconAddressBook from '@icon/system/regular/address-book.svg';
import type {
  ImportCategory,
  ImportCategoryConfig,
  ImportIcon,
  ImportProvider,
} from './providers';

// Order is promotion order: the sidebar card shows these left to right and
// its copy names the first few. Sources with an import ledger lead.
// Each pitch fills one line and most of a second at the default sidebar width.
export const IMPORT_CATEGORIES: Record<ImportCategory, ImportCategoryConfig> = {
  files: {
    category: 'files',
    get headline() {
      return t('connectorImport.filesHeadline');
    },
    get pitch() {
      return t('connectorImport.filesPitch');
    },
    get action() {
      return t('connectorImport.filesAction');
    },
    get dialogDescription() {
      return t('connectorImport.filesDialogDescription');
    },
    get dismissLabel() {
      return t('connectorImport.filesDismiss');
    },
    get appsLabel() {
      return t('connectorImport.filesAppsLabel');
    },
    items: 'documents and files',
    destination: 'my Macro Drive',
    providers: [
      {
        appSlug: 'notion',
        name: 'Notion',
        get detail() {
          return t('connectorImport.detailPagesAndWikis');
        },
        icon: IconNotion as ImportIcon,
        ledger: 'notion',
      },
      {
        // Drive comes with the Google integration's grant.
        appSlug: 'google',
        name: 'Google Drive',
        get detail() {
          return t('connectorImport.detailDocsPdfsAndFiles');
        },
        icon: IconGoogleDrive as ImportIcon,
        ledger: 'google_drive',
        ledgerFlag: enableGoogleDriveImport,
      },
      {
        appSlug: 'dropbox',
        name: 'Dropbox',
        get detail() {
          return t('connectorImport.detailFilesAndFolders');
        },
        icon: IconDropbox as ImportIcon,
      },
      {
        // OneDrive comes with the Microsoft integration's grant.
        appSlug: 'microsoft',
        name: 'OneDrive',
        get detail() {
          return t('connectorImport.detailFilesAndFolders');
        },
        icon: IconOneDrive as ImportIcon,
      },
      {
        appSlug: 'box',
        name: 'Box',
        get detail() {
          return t('connectorImport.detailFilesAndFolders');
        },
        icon: IconBox as ImportIcon,
      },
      {
        appSlug: 'confluence',
        name: 'Confluence',
        get detail() {
          return t('connectorImport.detailSpacesAndPages');
        },
        icon: IconConfluence as ImportIcon,
      },
    ],
  },
  tasks: {
    category: 'tasks',
    get headline() {
      return t('connectorImport.tasksHeadline');
    },
    get pitch() {
      return t('connectorImport.tasksPitch');
    },
    get action() {
      return t('connectorImport.tasksAction');
    },
    get dialogDescription() {
      return t('connectorImport.tasksDialogDescription');
    },
    get dismissLabel() {
      return t('connectorImport.tasksDismiss');
    },
    get appsLabel() {
      return t('connectorImport.tasksAppsLabel');
    },
    items: 'issues and tasks',
    destination: 'Macro tasks',
    providers: [
      {
        appSlug: 'linear',
        name: 'Linear',
        get detail() {
          return t('connectorImport.detailIssues');
        },
        icon: IconLinear as ImportIcon,
        ledger: 'linear',
      },
      {
        appSlug: 'jira',
        name: 'Jira',
        get detail() {
          return t('connectorImport.detailIssues');
        },
        icon: IconJira as ImportIcon,
        ledger: 'jira',
      },
      {
        appSlug: 'asana',
        name: 'Asana',
        get detail() {
          return t('connectorImport.detailTasks');
        },
        icon: IconAsana as ImportIcon,
        ledger: 'asana',
        ledgerFlag: enableAsanaImport,
      },
      {
        appSlug: 'clickup',
        name: 'ClickUp',
        get detail() {
          return t('connectorImport.detailTasks');
        },
        icon: ClickUpIcon,
        ledger: 'clickup',
        flag: enableClickupImport,
      },
      {
        appSlug: 'github',
        name: 'GitHub',
        get detail() {
          return t('connectorImport.detailIssues');
        },
        icon: IconGithub as ImportIcon,
        // Connects through the Macro GitHub account link.
      },
      {
        appSlug: 'trello',
        name: 'Trello',
        get detail() {
          return t('connectorImport.detailCards');
        },
        icon: IconTrello as ImportIcon,
      },
      {
        appSlug: 'monday',
        name: 'monday.com',
        get detail() {
          return t('connectorImport.detailItems');
        },
        icon: IconMonday as ImportIcon,
      },
    ],
  },
  crm: {
    category: 'crm',
    get headline() {
      return t('connectorImport.crmHeadline');
    },
    get pitch() {
      return t('connectorImport.crmPitch');
    },
    get action() {
      return t('connectorImport.crmAction');
    },
    get dialogDescription() {
      return t('connectorImport.crmDialogDescription');
    },
    get dismissLabel() {
      return t('connectorImport.crmDismiss');
    },
    get appsLabel() {
      return t('connectorImport.crmAppsLabel');
    },
    items: 'companies and contacts',
    destination: 'the Macro CRM',
    providers: [
      {
        appSlug: 'hubspot',
        name: 'HubSpot',
        get detail() {
          return t('connectorImport.detailCompaniesContactsAndDeals');
        },
        ledger: 'hubspot',
        icon: IconHubSpot as ImportIcon,
      },
      {
        appSlug: 'attio',
        name: 'Attio',
        get detail() {
          return t('connectorImport.detailCompaniesPeopleAndDeals');
        },
        ledger: 'attio',
        // Off until the REST reader is proved against a real Attio workspace.
        flag: enableAttioImport,
        // No Attio logo in the icon set yet: Macro's address-book glyph.
        icon: IconAddressBook as ImportIcon,
      },
      {
        appSlug: 'salesforce_rest_api',
        name: 'Salesforce',
        get detail() {
          return t('connectorImport.detailAccountsAndContacts');
        },
        icon: IconSalesforce as ImportIcon,
      },
      {
        appSlug: 'close',
        name: 'Close',
        get detail() {
          return t('connectorImport.detailLeadsAndContacts');
        },
        icon: IconClose as ImportIcon,
      },
      {
        appSlug: 'airtable_oauth',
        name: 'Airtable',
        get detail() {
          return t('connectorImport.detailRecordsFromABase');
        },
        icon: IconAirtable as ImportIcon,
      },
    ],
  },
  channels: {
    category: 'channels',
    get headline() {
      return t('connectorImport.channelsHeadline');
    },
    get pitch() {
      return t('connectorImport.channelsPitch');
    },
    get action() {
      return t('connectorImport.channelsAction');
    },
    get dialogDescription() {
      return t('connectorImport.channelsDialogDescription');
    },
    get dismissLabel() {
      return t('connectorImport.channelsDismiss');
    },
    get appsLabel() {
      return t('connectorImport.channelsAppsLabel');
    },
    items: 'channels',
    destination: 'Macro channels',
    providers: [
      {
        appSlug: 'slack',
        name: 'Slack',
        get detail() {
          return t('connectorImport.detailChannels');
        },
        icon: IconSlack as ImportIcon,
        ledger: 'slack',
      },
    ],
  },
};

/** Whether a row's rollout flag is on for the user. */
export type FlagOn = (flag: RemoteFlag) => boolean;

/**
 * A category with only the providers offered now: a row waiting on a rollout
 * flag shows while `flagOn` says its flag is on, and a row whose ledger
 * import waits on one is an agent-led import until that flag is on. Pass a
 * reactive `flagOn` (`useImportFlags`) and read the result in a reactive scope.
 */
export function offeredCategory(
  config: ImportCategoryConfig,
  flagOn: FlagOn
): ImportCategoryConfig {
  return {
    ...config,
    providers: config.providers
      .filter((provider) => !provider.flag || flagOn(provider.flag))
      .map((provider) =>
        provider.ledgerFlag && !flagOn(provider.ledgerFlag)
          ? { ...provider, ledger: undefined }
          : provider
      ),
  };
}

/** What the connectors catalog offers to connect now. */
export type CatalogOffer = {
  /** False until the catalog has loaded, or when it failed to. */
  loaded: boolean;
  /** Whether the catalog lists `appSlug` as connectable now. */
  available(appSlug: string): boolean;
};

/**
 * The providers a user can act on: those the catalog offers to connect, plus
 * any they already hold an importable connection to. A hardcoded row the
 * catalog stopped serving (an integration pulled for review) would only fail
 * on Connect. Until the catalog has loaded nothing is known, so every row
 * stays.
 */
export function servedProviders(
  providers: readonly ImportProvider[],
  catalog: CatalogOffer,
  importable: ReadonlySet<string>
): ImportProvider[] {
  if (!catalog.loaded) return [...providers];
  return providers.filter(
    (provider) =>
      catalog.available(provider.appSlug) || importable.has(provider.appSlug)
  );
}

/** Where Macro can import an app's data from, if it can. */
export function importSourceFor(
  appSlug: string,
  flagOn: FlagOn
): { config: ImportCategoryConfig; provider: ImportProvider } | undefined {
  for (const category of Object.values(IMPORT_CATEGORIES)) {
    const config = offeredCategory(category, flagOn);
    const provider = config.providers.find(
      (row) => row.appSlug === integrationId(appSlug)
    );
    if (provider) return { config, provider };
  }
  return undefined;
}
