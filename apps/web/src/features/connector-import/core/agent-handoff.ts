import { match } from 'ts-pattern';
import type { ImportCategoryConfig, ImportProvider } from './providers';

/** What the agent chat that runs an import opens with. */
export type AgentImportHandoff = {
  /** Unsent composer text the user can adjust before sending. */
  input: string;
  /** Private guidance for the agent; never shown in the transcript. */
  instructions: string;
};

function createWith(config: ImportCategoryConfig): string {
  return match(config.category)
    .with(
      'files',
      () =>
        'Create each document with CreateDocument, converting its content to markdown. Keep the original title.'
    )
    .with(
      'tasks',
      () =>
        'Create each one with CreateDocument and isTask true. Keep the title, put the description in the body, and set status, assignee, and due date with SetEntityProperty when the source has them.'
    )
    .with(
      'crm',
      () =>
        'Check ListCompanies first so nothing is duplicated, then use CreateCompany and CreateContact. When the source has them, set custom properties with SetEntityProperty and add deals (stage, owner, revenue) to a pipeline with AddToPipeline.'
    )
    .with(
      'channels',
      () =>
        'Create each channel with CreateChannel, keeping its name and purpose.'
    )
    .exhaustive();
}

/** Ledger bookkeeping, so neither the user nor a teammate imports twice. */
function ledgerSteps(provider: ImportProvider): string[] {
  if (!provider.ledger) return [];
  return [
    `Check ListImportEntities for source ${provider.ledger} first and leave out anything already imported or declined.`,
    `After creating each item, record it with CreateImportEntity: source ${provider.ledger}, status imported, and the new entityId.`,
  ];
}

/**
 * Notion runs Macro's workspace importer: the agent asks who should see the
 * import, plans it with ImportFromNotion, and presents the plan for review.
 */
const NOTION_WORKSPACE_HANDOFF: AgentImportHandoff = {
  input: 'Import my Notion workspace into Macro.',
  instructions: [
    "The user started this from Macro's import dialog and has just connected Notion.",
    'Import their workspace with ImportFromNotion: ask who should see it if the tool says to, plan it, and present the plan for review right away.',
    'Never recreate Notion pages with CreateDocument or ImportNotionPage, and never edit or delete anything in Notion.',
  ].join(' '),
};

/**
 * HubSpot runs Macro's CRM importer: companies, contacts, deal pipelines and
 * deals, planned with ImportFromHubspot and presented for review.
 */
const HUBSPOT_HANDOFF: AgentImportHandoff = {
  input: 'Import my HubSpot CRM into Macro.',
  instructions: [
    "The user started this from Macro's import dialog and has just connected HubSpot.",
    'Use ImportFromHubspot to plan it and present the import review right away.',
    'Never recreate companies, contacts or deals with other tools, and never edit or delete anything in HubSpot.',
  ].join(' '),
};

/**
 * Attio runs the same CRM importer: companies, people, one deal pipeline and
 * deals, read through the user's Attio connection with ImportFromAttio.
 */
const ATTIO_HANDOFF: AgentImportHandoff = {
  input: 'Import my Attio CRM into Macro.',
  instructions: [
    "The user started this from Macro's import dialog and has just connected Attio.",
    'Use ImportFromAttio to plan it and present the import review right away.',
    'Never recreate companies, people or deals with other tools, and never edit or delete anything in Attio.',
  ].join(' '),
};

/**
 * Google Drive runs Macro's Drive importer: My Drive's folders, Docs and
 * files, planned with ImportFromGoogleDrive and presented for review.
 */
const GOOGLE_DRIVE_HANDOFF: AgentImportHandoff = {
  input: 'Import my Google Drive into Macro.',
  instructions: [
    "The user started this from Macro's import dialog and has just connected Google Drive.",
    'Use ImportFromGoogleDrive to plan it and present the import review right away.',
    'Never recreate documents or files with other tools, and never edit or delete anything in Google Drive.',
  ].join(' '),
};

export function agentImportHandoff(
  config: ImportCategoryConfig,
  provider: ImportProvider
): AgentImportHandoff {
  return match(provider.ledger)
    .with('notion', () => NOTION_WORKSPACE_HANDOFF)
    .with('hubspot', () => HUBSPOT_HANDOFF)
    .with('attio', () => ATTIO_HANDOFF)
    .with('google_drive', () => GOOGLE_DRIVE_HANDOFF)
    .with('linear', () => trackerHandoff(provider, 'ImportFromLinear'))
    .with('jira', () => trackerHandoff(provider, 'ImportFromJira'))
    .with('asana', () => trackerHandoff(provider, 'ImportFromAsana'))
    .with('clickup', () => trackerHandoff(provider, 'ImportFromClickup'))
    .with('slack', undefined, () => connectorHandoff(config, provider))
    .exhaustive();
}

/** A tracker runs Macro's workspace importer through its own tool. */
function trackerHandoff(
  provider: ImportProvider,
  tool: string
): AgentImportHandoff {
  return {
    input: `Import my ${provider.name} workspace into Macro.`,
    instructions: [
      `The user started this from Macro's import dialog and has just connected ${provider.name}.`,
      `Use ${tool} to plan their workspace, ask who should see it if required, and present the import review right away.`,
      `Never recreate plan items with other tools, and never edit or delete anything in ${provider.name}.`,
    ].join(' '),
  };
}

/** Any other app is imported by the agent through its connector tools. */
function connectorHandoff(
  config: ImportCategoryConfig,
  provider: ImportProvider
): AgentImportHandoff {
  return {
    input: `Import my most recent ${config.items} from ${provider.name} into ${config.destination}.`,
    instructions: [
      `The user started this from Macro's import dialog and has just connected ${provider.name}.`,
      `Use the ${provider.name} connector tools to find their most relevant recent ${config.items}.`,
      ...ledgerSteps(provider),
      `Before creating anything, show a short numbered list and ask which ones to bring over.`,
      createWith(config),
      `Only read from ${provider.name}; never edit or delete anything there.`,
      'Finish with links to everything you created.',
    ].join(' '),
  };
}
