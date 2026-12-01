import { enableGoogleDriveImport } from '@core/constant/featureFlags';
import { describe, expect, it } from 'vitest';
import { agentImportHandoff } from './agent-handoff';
import { IMPORT_CATEGORIES, importSourceFor, offeredCategory } from './catalog';

const files = IMPORT_CATEGORIES.files;
const withDriveFlag = (override: boolean) => ({
  ...files,
  providers: files.providers.map((provider) =>
    provider.appSlug === 'google_drive'
      ? {
          ...provider,
          ledgerFlag: { key: 'enable-google-drive-import', override },
        }
      : provider
  ),
});
const drive = (config: typeof files) =>
  offeredCategory(config).providers.find(
    (provider) => provider.appSlug === 'google_drive'
  )!;

describe('offered import providers', () => {
  it('leaves every row without a rollout flag as it is', () => {
    for (const config of Object.values(IMPORT_CATEGORIES)) {
      const offered = offeredCategory(config).providers;
      expect(offered.map((row) => row.appSlug)).toEqual(
        config.providers.map((row) => row.appSlug)
      );
      for (const row of config.providers.filter((row) => !row.ledgerFlag)) {
        expect(offered).toContainEqual(row);
      }
    }
  });

  it('offers Google Drive as the agent-led import while its flag is off', () => {
    const off = drive(withDriveFlag(false));
    expect(off.ledger).toBeUndefined();
    const handoff = agentImportHandoff(files, off);
    expect(handoff.input).toBe(
      'Import my most recent documents and files from Google Drive into my Macro Drive.'
    );
    expect(handoff.instructions).not.toContain('ImportFromGoogleDrive');
    expect(handoff.instructions).not.toContain('CreateImportEntity');
  });

  it("runs Macro's Drive importer once its flag is on", () => {
    const on = drive(withDriveFlag(true));
    expect(on.ledger).toBe('google_drive');
    const handoff = agentImportHandoff(files, on);
    expect(handoff.input).toBe('Import my Google Drive into Macro.');
    expect(handoff.instructions).toContain('ImportFromGoogleDrive');
  });

  it('keeps the Drive importer off by default', () => {
    // No env override and no PostHog answer: the flag reads off.
    expect(enableGoogleDriveImport.override).toBeUndefined();
    expect(importSourceFor('google_drive')?.provider.ledger).toBeUndefined();
  });
});
