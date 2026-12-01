import { describe, expect, it } from 'vitest';
import { type FlagOn, IMPORT_CATEGORIES, offeredCategory } from './catalog';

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
        config.providers.map((provider) => provider.appSlug)
      );
    }
  });

  it('hides a flagged row while its flag is off and offers it once on', () => {
    expect(slugs(flagged, off)).not.toContain('hubspot');
    expect(slugs(flagged, () => true)).toContain('hubspot');
    expect(slugs(flagged, off)).toContain('salesforce_rest_api');
  });

  it('keeps Asana an agent-led import until its ledger flag is on', () => {
    const tasks = IMPORT_CATEGORIES.tasks;
    const withFlag = (override: boolean) => ({
      ...tasks,
      providers: tasks.providers.map((provider) =>
        provider.appSlug === 'asana'
          ? {
              ...provider,
              ledgerFlag: { key: 'enable-asana-import', override },
            }
          : provider
      ),
    });
    const asana = (override: boolean) =>
      offeredCategory(withFlag(override)).providers.find(
        (provider) => provider.appSlug === 'asana'
      );
    expect(asana(false)?.ledger).toBeUndefined();
    expect(asana(true)?.ledger).toBe('asana');
    expect(
      tasks.providers.find((provider) => provider.appSlug === 'asana')
        ?.ledgerFlag?.key
    ).toBe('enable-asana-import');
  });
});
