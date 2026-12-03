import { describe, expect, it } from 'vitest';
import { agentImportHandoff } from './agent-handoff';
import { IMPORT_CATEGORIES } from './catalog';

describe('agent import handoff', () => {
  it('asks before creating and never writes back to the source', () => {
    const crm = IMPORT_CATEGORIES.crm;
    const salesforce = crm.providers.find(
      (p) => p.appSlug === 'salesforce_rest_api'
    )!;
    const handoff = agentImportHandoff(crm, salesforce);
    expect(handoff.input).toBe(
      'Import my most recent companies and contacts from Salesforce into the Macro CRM.'
    );
    expect(handoff.instructions).toContain('ask which ones to bring over');
    expect(handoff.instructions).toContain('CreateCompany');
    expect(handoff.instructions).toContain('never edit or delete');
  });

  it("imports HubSpot through Macro's CRM importer", () => {
    const crm = IMPORT_CATEGORIES.crm;
    const hubspot = crm.providers.find((p) => p.appSlug === 'hubspot')!;
    const handoff = agentImportHandoff(crm, hubspot);
    expect(handoff.input).toBe('Import my HubSpot CRM into Macro.');
    expect(handoff.instructions).toContain('ImportFromHubspot');
    expect(handoff.instructions).not.toContain('CreateCompany');
    expect(handoff.instructions).not.toContain('CreateImportEntity');
  });

  it("imports Attio through Macro's CRM importer", () => {
    const crm = IMPORT_CATEGORIES.crm;
    const attio = crm.providers.find((p) => p.appSlug === 'attio')!;
    const handoff = agentImportHandoff(crm, attio);
    expect(handoff.input).toBe('Import my Attio CRM into Macro.');
    expect(handoff.instructions).toContain('ImportFromAttio');
    expect(handoff.instructions).toContain('never edit or delete');
    expect(handoff.instructions).not.toContain('CreateCompany');
    expect(handoff.instructions).not.toContain('CreateImportEntity');
  });

  it("imports the Notion workspace through Macro's importer", () => {
    const files = IMPORT_CATEGORIES.files;
    const notion = files.providers.find((p) => p.appSlug === 'notion')!;
    const handoff = agentImportHandoff(files, notion);
    expect(handoff.input).toBe('Import my Notion workspace into Macro.');
    expect(handoff.instructions).toContain('ImportFromNotion');
    expect(handoff.instructions).not.toContain('CreateImportEntity');
  });

  it('uses the reviewed Linear importer', () => {
    const tasks = IMPORT_CATEGORIES.tasks;
    const linear = tasks.providers.find((p) => p.appSlug === 'linear')!;
    const { instructions } = agentImportHandoff(tasks, linear);
    expect(instructions).toContain('ImportFromLinear');
    expect(instructions).not.toContain('CreateImportEntity');
  });

  it('uses the reviewed Asana importer once its ledger is offered', () => {
    const tasks = IMPORT_CATEGORIES.tasks;
    const asana = tasks.providers.find((p) => p.appSlug === 'asana')!;
    expect(agentImportHandoff(tasks, asana).instructions).toContain(
      'ImportFromAsana'
    );
    const handedOff = agentImportHandoff(tasks, {
      ...asana,
      ledger: undefined,
    });
    expect(handedOff.instructions).toContain('Asana connector tools');
    expect(handedOff.instructions).not.toContain('ImportFromAsana');
  });

  it('uses the reviewed Jira importer', () => {
    const tasks = IMPORT_CATEGORIES.tasks;
    const jira = tasks.providers.find((p) => p.appSlug === 'jira')!;
    expect(agentImportHandoff(tasks, jira).instructions).toContain(
      'ImportFromJira'
    );
  });

  it('uses the reviewed ClickUp importer', () => {
    const tasks = IMPORT_CATEGORIES.tasks;
    const clickup = tasks.providers.find((p) => p.appSlug === 'clickup')!;
    const { instructions } = agentImportHandoff(tasks, clickup);
    expect(instructions).toContain('ImportFromClickup');
    expect(instructions).not.toContain('ListImportEntities');
    expect(instructions).not.toContain('CreateDocument');
  });

  it('uses the reviewed Autodesk Fusion importer', () => {
    const files = IMPORT_CATEGORIES.files;
    const fusion = files.providers.find((p) => p.appSlug === 'autodesk')!;
    const handoff = agentImportHandoff(files, fusion);
    expect(handoff.input).toBe('Import my Autodesk Fusion files into Macro.');
    expect(handoff.instructions).toContain('ImportFromFusion');
    expect(handoff.instructions).toContain('present the import review');
    expect(handoff.instructions).toContain('never change anything in Autodesk');
    expect(handoff.instructions).not.toContain('CreateDocument');
    expect(handoff.instructions).not.toContain('CreateImportEntity');
  });
});

describe('import catalog', () => {
  it('gives every category unique providers led by a ledger source where one exists', () => {
    for (const config of Object.values(IMPORT_CATEGORIES)) {
      const slugs = config.providers.map((p) => p.appSlug);
      expect(new Set(slugs).size).toBe(slugs.length);
      const ledger = config.providers.findIndex((p) => p.ledger);
      expect(ledger === -1 || ledger === 0).toBe(true);
    }
  });
});
