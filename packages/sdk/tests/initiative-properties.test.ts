import { afterEach, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

test('an initiative links companies and contacts and reads them back as INITIATIVE', async () => {
  const requests: { method: string; path: string; body: unknown }[] = [];
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      const text = request.method === 'GET' ? '' : await request.text();
      requests.push({
        method: request.method,
        path,
        body: text ? JSON.parse(text) : undefined,
      });
      if (request.method === 'PUT') return new Response(null, { status: 204 });
      return Response.json({ entity_id: 'initiative-1', properties: [] });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { properties: 'https://properties.test' },
  });
  const initiative = macro.initiatives.byId('initiative-1');
  const companies = macro.properties.definition(
    '00000001-0000-0000-0000-00000000000c',
  );
  const contacts = macro.properties.definition(
    '00000001-0000-0000-0000-000000000013',
  );

  await initiative.setProperty(companies, {
    type: 'multi_entity_reference',
    references: [{ entity_type: 'COMPANY', entity_id: 'company-1' }],
  });
  await initiative.setProperty(contacts, {
    type: 'multi_entity_reference',
    references: [{ entity_type: 'CONTACT', entity_id: 'contact-1' }],
  });
  expect(await initiative.properties()).toEqual([]);
  expect(initiative.propertyReference()).toEqual({
    entity_type: 'INITIATIVE',
    entity_id: 'initiative-1',
  });
  expect(requests).toEqual([
    {
      method: 'PUT',
      path: '/properties/entities/INITIATIVE/initiative-1/00000001-0000-0000-0000-00000000000c',
      body: {
        value: {
          type: 'multi_entity_reference',
          references: [{ entity_type: 'COMPANY', entity_id: 'company-1' }],
        },
      },
    },
    {
      method: 'PUT',
      path: '/properties/entities/INITIATIVE/initiative-1/00000001-0000-0000-0000-000000000013',
      body: {
        value: {
          type: 'multi_entity_reference',
          references: [{ entity_type: 'CONTACT', entity_id: 'contact-1' }],
        },
      },
    },
    {
      method: 'GET',
      path: '/properties/entities/INITIATIVE/initiative-1',
      body: undefined,
    },
  ]);
});
