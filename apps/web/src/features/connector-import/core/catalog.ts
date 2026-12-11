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
    headline: 'Bring your files to Macro',
    pitch:
      'Import docs and files from Notion, Google Drive, Dropbox, and more.',
    action: 'Import files',
    dialogDescription:
      'Connect an app, then pick what to bring into your Drive with the agent.',
    items: 'documents and files',
    destination: 'my Macro Drive',
    providers: [
      {
        appSlug: 'notion',
        name: 'Notion',
        detail: 'Pages and wikis',
        icon: IconNotion as ImportIcon,
        ledger: 'notion',
      },
      {
        // Drive comes with the Google integration's grant.
        appSlug: 'google',
        name: 'Google Drive',
        detail: 'Docs, PDFs, and files',
        icon: IconGoogleDrive as ImportIcon,
        ledger: 'google_drive',
        ledgerFlag: enableGoogleDriveImport,
      },
      {
        appSlug: 'dropbox',
        name: 'Dropbox',
        detail: 'Files and folders',
        icon: IconDropbox as ImportIcon,
      },
      {
        // OneDrive comes with the Microsoft integration's grant.
        appSlug: 'microsoft',
        name: 'OneDrive',
        detail: 'Files and folders',
        icon: IconOneDrive as ImportIcon,
      },
      {
        appSlug: 'box',
        name: 'Box',
        detail: 'Files and folders',
        icon: IconBox as ImportIcon,
      },
      {
        appSlug: 'confluence',
        name: 'Confluence',
        detail: 'Spaces and pages',
        icon: IconConfluence as ImportIcon,
      },
    ],
  },
  tasks: {
    category: 'tasks',
    headline: 'Bring your tasks to Macro',
    pitch:
      'Import issues and tasks from Linear, Jira, Asana, GitHub, and more.',
    action: 'Import tasks',
    dialogDescription:
      'Connect an app, then pick which tasks to bring over with the agent.',
    items: 'issues and tasks',
    destination: 'Macro tasks',
    providers: [
      {
        appSlug: 'linear',
        name: 'Linear',
        detail: 'Issues',
        icon: IconLinear as ImportIcon,
        ledger: 'linear',
      },
      {
        appSlug: 'jira',
        name: 'Jira',
        detail: 'Issues',
        icon: IconJira as ImportIcon,
        ledger: 'jira',
      },
      {
        appSlug: 'asana',
        name: 'Asana',
        detail: 'Tasks',
        icon: IconAsana as ImportIcon,
        ledger: 'asana',
        ledgerFlag: enableAsanaImport,
      },
      {
        appSlug: 'clickup',
        name: 'ClickUp',
        detail: 'Tasks',
        icon: ClickUpIcon,
        ledger: 'clickup',
        flag: enableClickupImport,
      },
      {
        appSlug: 'github',
        name: 'GitHub',
        detail: 'Issues',
        icon: IconGithub as ImportIcon,
        // Connects through the Macro GitHub account link.
      },
      {
        appSlug: 'trello',
        name: 'Trello',
        detail: 'Cards',
        icon: IconTrello as ImportIcon,
      },
      {
        appSlug: 'monday',
        name: 'monday.com',
        detail: 'Items',
        icon: IconMonday as ImportIcon,
      },
    ],
  },
  crm: {
    category: 'crm',
    headline: 'Bring your customers to Macro',
    pitch: 'Import companies and contacts from HubSpot, Salesforce, and more.',
    action: 'Import customers',
    dialogDescription:
      'Connect an app, and the agent brings its companies and contacts into your CRM.',
    items: 'companies and contacts',
    destination: 'the Macro CRM',
    providers: [
      {
        appSlug: 'hubspot',
        name: 'HubSpot',
        detail: 'Companies, contacts and deals',
        ledger: 'hubspot',
        icon: IconHubSpot as ImportIcon,
      },
      {
        appSlug: 'attio',
        name: 'Attio',
        detail: 'Companies, people and deals',
        ledger: 'attio',
        // Off until the REST reader is proved against a real Attio workspace.
        flag: enableAttioImport,
        // No Attio logo in the icon set yet: Macro's address-book glyph.
        icon: IconAddressBook as ImportIcon,
      },
      {
        appSlug: 'salesforce_rest_api',
        name: 'Salesforce',
        detail: 'Accounts and contacts',
        icon: IconSalesforce as ImportIcon,
      },
      {
        appSlug: 'close',
        name: 'Close',
        detail: 'Leads and contacts',
        icon: IconClose as ImportIcon,
      },
      {
        appSlug: 'airtable_oauth',
        name: 'Airtable',
        detail: 'Records from a base',
        icon: IconAirtable as ImportIcon,
      },
    ],
  },
  channels: {
    category: 'channels',
    headline: 'Create or import channels',
    pitch:
      'Import Slack channels and members, with or without message history.',
    action: 'Import from Slack',
    dialogDescription:
      'Connect Slack to pick channels with the agent, or upload an export to bring history.',
    items: 'channels',
    destination: 'Macro channels',
    providers: [
      {
        appSlug: 'slack',
        name: 'Slack',
        detail: 'Channels',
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
