import { describe, expect, it } from 'vitest';
import {
  appsByIntegration,
  integrationId,
  integrationKey,
} from './integration-id';

describe('integrationId', () => {
  it('reads an old product id as its integration', () => {
    expect(integrationId('google_drive')).toBe('google');
    expect(integrationId('microsoft_entra-id')).toBe('microsoft');
  });

  it('keeps every other slug', () => {
    expect(integrationId('google')).toBe('google');
    expect(integrationId('google_calendar')).toBe('google_calendar');
    expect(integrationId('linear')).toBe('linear');
  });
});

describe('integrationKey', () => {
  it('aliases an app key and leaves a server key alone', () => {
    expect(integrationKey('app/microsoft_onedrive')).toBe('app/microsoft');
    expect(integrationKey('app/slack')).toBe('app/slack');
    expect(integrationKey('server/google_drive')).toBe('server/google_drive');
  });
});

describe('appsByIntegration', () => {
  it('lists each integration once, under its id', () => {
    expect(
      appsByIntegration([
        { app_slug: 'google_drive', server_name: 'Google Drive' },
        { app_slug: 'linear', server_name: 'Linear' },
        { app_slug: 'google', server_name: 'Google' },
        { app_slug: 'google_sheets', server_name: 'Google Sheets' },
      ])
    ).toEqual([
      { app_slug: 'google', server_name: 'Google Drive' },
      { app_slug: 'linear', server_name: 'Linear' },
    ]);
  });
});
