import { Client } from '@opensearch-project/opensearch';
import { serve, type Server } from 'bun';
import { describe, expect, test } from 'bun:test';
import {
  addCalendarPeopleNames,
  CALENDAR_PEOPLE_NAMES_MAPPING,
} from './add_calendar_people_names';

type MappingServerOptions = {
  exists?: boolean;
  acknowledged?: boolean;
  reject?: boolean;
};
type MappingRequest = { method: string; path: string; body: unknown };

function mappingServer(options: MappingServerOptions = {}): {
  client: Client;
  server: Server<undefined>;
  requests: MappingRequest[];
} {
  const requests: MappingRequest[] = [];
  const server = serve({
    port: 0,
    async fetch(request) {
      const path = new URL(request.url).pathname;
      const body = request.method === 'HEAD' ? null : await request.json();
      requests.push({ method: request.method, path, body });
      if (request.method === 'HEAD') {
        return new Response(null, {
          status: options.exists === false ? 404 : 200,
        });
      }
      if (options.reject) {
        return Response.json({ error: 'conflicting mapping' }, { status: 400 });
      }
      return Response.json({ acknowledged: options.acknowledged ?? true });
    },
  });
  const client = new Client({ node: server.url.toString() });
  return { client, server, requests };
}

describe('addCalendarPeopleNames', () => {
  test('maps both name fields as text with the standard analyzer', () => {
    expect(CALENDAR_PEOPLE_NAMES_MAPPING).toEqual({
      organizer_names: { type: 'text' },
      attendee_names: { type: 'text' },
    });
  });

  test('adds only the name fields to the live alias and can be rerun', async () => {
    const { client, server, requests } = mappingServer();
    try {
      await addCalendarPeopleNames(client, false);
      await addCalendarPeopleNames(client, false);
      expect(requests.filter((request) => request.method !== 'HEAD')).toEqual([
        {
          method: 'POST',
          path: '/calendar_events/_mapping',
          body: { properties: CALENDAR_PEOPLE_NAMES_MAPPING },
        },
        {
          method: 'POST',
          path: '/calendar_events/_mapping',
          body: { properties: CALENDAR_PEOPLE_NAMES_MAPPING },
        },
      ]);
    } finally {
      await client.close();
      server.stop();
    }
  });

  test('dry run never writes', async () => {
    const { client, server, requests } = mappingServer();
    try {
      await addCalendarPeopleNames(client, true, 'calendar_events_v1');
      expect(requests).toEqual([
        { method: 'HEAD', path: '/calendar_events_v1', body: null },
      ]);
    } finally {
      await client.close();
      server.stop();
    }
  });

  const failureCases: MappingServerOptions[] = [
    { exists: false },
    { acknowledged: false },
    { reject: true },
  ];
  for (const options of failureCases) {
    test(`fails clearly: ${JSON.stringify(options)}`, async () => {
      const { client, server, requests } = mappingServer(options);
      try {
        await expect(addCalendarPeopleNames(client, false)).rejects.toThrow();
        if (options.exists === false) {
          expect(requests).toHaveLength(1);
        }
      } finally {
        await client.close();
        server.stop();
      }
    });
  }
});
