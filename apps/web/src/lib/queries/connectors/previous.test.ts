import { describe, expect, it, vi } from 'vitest';

vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {},
}));

import { previousAppsByIntegration } from './previous';

describe('previousAppsByIntegration', () => {
  it('names an old product as its integration, once', () => {
    expect(
      previousAppsByIntegration([
        { slug: 'google_drive', name: 'Google Drive', connectable: false },
        { slug: 'google_sheets', name: 'Google Sheets', connectable: true },
        { slug: 'linear', name: 'Linear', connectable: true },
      ])
    ).toEqual([
      { slug: 'google', name: 'Google Drive', connectable: true },
      { slug: 'linear', name: 'Linear', connectable: true },
    ]);
  });
});
