import { ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import { createArtifactsClient } from './artifacts';
import type { dssFetch } from './client';

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';

function recordingClient() {
  const fetch = vi.fn(async () => ok(null));
  // The client only forwards a path and init; the fake answers every call.
  const client = createArtifactsClient(fetch as unknown as typeof dssFetch);
  return { client, fetch };
}

describe('createArtifactsClient', () => {
  it('asks for the public page and View as visitor by scene only', async () => {
    const { client, fetch } = recordingClient();

    await client.publicView(DOCUMENT, { scene: 'summary' });
    await client.visitorPreview(DOCUMENT, {});

    expect(fetch.mock.calls).toEqual([
      [
        `/artifacts/${DOCUMENT}/public`,
        { method: 'POST', body: '{"scene":"summary"}' },
      ],
      [
        `/artifacts/${DOCUMENT}/visitor-preview`,
        { method: 'POST', body: '{}' },
      ],
    ]);
  });

  it('reports a page and reviews its reports by artifact', async () => {
    const { client, fetch } = recordingClient();

    await client.report(DOCUMENT, { reason: 'Asks for a password' });
    await client.reviewReports(DOCUMENT, 'take_down');

    expect(fetch.mock.calls).toEqual([
      [
        `/artifacts/${DOCUMENT}/reports`,
        { method: 'POST', body: '{"reason":"Asks for a password"}' },
      ],
      [
        `/artifacts/reports/${DOCUMENT}/review`,
        { method: 'POST', body: '{"decision":"take_down"}' },
      ],
    ]);
  });

  it('reads and writes the team switch at the team route', async () => {
    const { client, fetch } = recordingClient();

    await client.teamSettings();
    await client.updateTeamSettings({ publicLinksEnabled: true });

    expect(fetch.mock.calls).toEqual([
      ['/artifacts/team-settings'],
      [
        '/artifacts/team-settings',
        { method: 'PUT', body: '{"publicLinksEnabled":true}' },
      ],
    ]);
  });
});
