import { type ResultError, ThrownResultError } from '@core/util/result';
import { ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import { createArtifactsClient, isLinkOnly } from './artifacts';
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

  it('marks only the link-only refusal of a person’s own view', async () => {
    const { client, fetch } = recordingClient();
    await client.view(DOCUMENT, {});
    const init = (fetch.mock.calls[0] as unknown[])[1] as {
      errorResponseHandler: (response: Response) => Promise<ResultError>;
    };

    const linkOnly = await init.errorResponseHandler(
      Response.json({ code: 'link_only', message: 'link' }, { status: 403 })
    );
    expect(isLinkOnly(new ThrownResultError([linkOnly]))).toBe(true);

    const forbidden = await init.errorResponseHandler(
      Response.json({ message: 'no' }, { status: 403 })
    );
    expect(forbidden.code).toBe('FORBIDDEN');
    expect(isLinkOnly(new ThrownResultError([forbidden]))).toBe(false);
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
