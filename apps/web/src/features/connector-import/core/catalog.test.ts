import { enableAttioImport } from '@core/constant/featureFlags';
import { describe, expect, it } from 'vitest';
import {
  type FlagOn,
  IMPORT_CATEGORIES,
  importSourceFor,
  offeredCategory,
} from './catalog';

const crm = IMPORT_CATEGORIES.crm;
const flagged = {
  ...crm,
  providers: crm.providers.map((provider) =>
    provider.appSlug === 'hubspot'
      ? {
          ...provider,
          flag: { key: 'enable-example-import', override: undefined },
        }
      : provider
  ),
};
const off: FlagOn = () => false;
const slugs = (config: typeof crm, flagOn: FlagOn) =>
  offeredCategory(config, flagOn).providers.map((provider) => provider.appSlug);

describe('offered import providers', () => {
  it('offers every row that waits on no flag', () => {
    for (const config of Object.values(IMPORT_CATEGORIES)) {
      expect(slugs(config, off)).toEqual(
        config.providers
          .filter((provider) => !provider.flag)
          .map((provider) => provider.appSlug)
      );
    }
  });

  it('hides a flagged row while its flag is off and offers it once on', () => {
    expect(slugs(flagged, off)).not.toContain('hubspot');
    expect(slugs(flagged, () => true)).toContain('hubspot');
    expect(slugs(flagged, off)).toContain('salesforce_rest_api');
  });

  it('keeps Asana an agent-led import until its ledger flag is on', () => {
    const asana = (flagOn: FlagOn) =>
      offeredCategory(IMPORT_CATEGORIES.tasks, flagOn).providers.find(
        (provider) => provider.appSlug === 'asana'
      );
    expect(asana(off)?.ledger).toBeUndefined();
    expect(asana((flag) => flag.key === 'enable-asana-import')?.ledger).toBe(
      'asana'
    );
  });

  it('keeps ClickUp behind enable-clickup-import, recorded under its ledger', () => {
    const clickup = IMPORT_CATEGORIES.tasks.providers.find(
      (provider) => provider.appSlug === 'clickup'
    );
    expect(clickup?.ledger).toBe('clickup');
    expect(clickup?.flag?.key).toBe('enable-clickup-import');
    expect(slugs(IMPORT_CATEGORIES.tasks, off)).not.toContain('clickup');
    expect(slugs(IMPORT_CATEGORIES.tasks, () => true)).toContain('clickup');
  });

  it('hides Attio while its rollout flag is off', () => {
    const attio = crm.providers.find(
      (provider) => provider.appSlug === 'attio'
    );
    expect(attio?.flag?.key).toBe('enable-attio-import');
    expect(enableAttioImport.override).toBeUndefined();

    expect(slugs(crm, off)).not.toContain('attio');
    expect(slugs(crm, () => true)).toContain('attio');
    expect(importSourceFor('attio', off)).toBeUndefined();
    expect(importSourceFor('attio', () => true)?.provider.name).toBe('Attio');
    expect(importSourceFor('hubspot', off)?.provider.name).toBe('HubSpot');
  });

  it('offers Autodesk Fusion with no flag, recorded under its ledger', () => {
    const fusion = IMPORT_CATEGORIES.files.providers.find(
      (provider) => provider.appSlug === 'autodesk'
    );
    expect(fusion?.name).toBe('Autodesk Fusion');
    expect(fusion?.ledger).toBe('fusion');
    expect(fusion?.flag).toBeUndefined();
    expect(fusion?.ledgerFlag).toBeUndefined();
    expect(importSourceFor('autodesk', off)?.provider.ledger).toBe('fusion');
  });
});
