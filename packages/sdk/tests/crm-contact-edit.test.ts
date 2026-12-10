import { afterEach, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

test('contact additions and company links invalidate detail only after success', async () => {
  const writes: { path: string; body: unknown }[] = [];
  const address = `contact@${'gmail.com'}`;
  let email: string | null = null;
  let companyId: string | null = 'company-1';
  let reject = false;
  let reads = 0;
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (request.method === 'PUT') {
        const body = await request.json();
        writes.push({ path, body });
        if (reject)
          return Response.json({ message: 'conflict' }, { status: 409 });
        if (path.endsWith('/email')) email = body.email;
        if (path.endsWith('/company')) companyId = body.companyId;
      } else {
        reads++;
      }
      return Response.json({
        id: 'contact-1',
        name: 'Example person',
        email,
        companyId,
        hidden: false,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-02T00:00:00Z',
        firstInteraction: '2026-10-01T00:00:00Z',
        lastInteraction: '2026-10-01T00:00:00Z',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { storage: 'https://storage.test' },
  });
  const contact = macro.crm.contactById('contact-1');
  expect(await contact.email()).toBeUndefined();
  await contact.setEmail(address);
  expect(await contact.email()).toBe(address);
  await contact.setCompany(macro.crm.companyById('company-2'));
  expect((await contact.company())?.id).toBe('company-2');
  expect(writes).toEqual([
    {
      path: '/crm/contacts/contact-1/email',
      body: { email: address },
    },
    {
      path: '/crm/contacts/contact-1/company',
      body: { companyId: 'company-2' },
    },
  ]);
  const readsBeforeFailure = reads;
  reject = true;
  await expect(contact.setEmail('third@example.com')).rejects.toThrow();
  expect(await contact.email()).toBe(address);
  expect(reads).toBe(readsBeforeFailure);
});

test('contact addresses and the company link use their own routes', async () => {
  const writes: { method: string; path: string; body: unknown }[] = [];
  let emails = ['first@example.com'];
  let companyId: string | null = 'company-1';
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (request.method !== 'GET') {
        const text = await request.text();
        const body = text ? JSON.parse(text) : undefined;
        writes.push({ method: request.method, path, body });
        if (request.method === 'PUT' && path.endsWith('/emails'))
          emails = [...emails, body.email];
        if (request.method === 'DELETE' && path.endsWith('/emails'))
          emails = emails.filter((email) => email !== body.email);
        if (request.method === 'DELETE' && path.endsWith('/company'))
          companyId = null;
      }
      return Response.json({
        id: 'contact-1',
        name: 'Example person',
        email: emails[0] ?? null,
        emails,
        companyId,
        companyDomain: false,
        companyDomainEmails: [],
        hidden: false,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-02T00:00:00Z',
        firstInteraction: '2026-10-01T00:00:00Z',
        lastInteraction: '2026-10-01T00:00:00Z',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { storage: 'https://storage.test' },
  });
  const contact = macro.crm.contactById('contact-1');

  await contact.addEmail('second+tag@example.com');
  expect(await contact.emails()).toEqual([
    'first@example.com',
    'second+tag@example.com',
  ]);
  await contact.removeEmail('first@example.com');
  expect(await contact.email()).toBe('second+tag@example.com');
  await contact.unlinkCompany();
  expect(await contact.company()).toBeUndefined();
  expect(await contact.companyDomain()).toBe(false);

  // An address goes in the body, never the path.
  expect(writes).toEqual([
    {
      method: 'PUT',
      path: '/crm/contacts/contact-1/emails',
      body: { email: 'second+tag@example.com' },
    },
    {
      method: 'DELETE',
      path: '/crm/contacts/contact-1/emails',
      body: { email: 'first@example.com' },
    },
    {
      method: 'DELETE',
      path: '/crm/contacts/contact-1/company',
      body: undefined,
    },
  ]);
});

test('a LinkedIn link is set and cleared on its own route and read back', async () => {
  const writes: { method: string; path: string; body: unknown }[] = [];
  let linkedinUrl: string | null = null;
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (request.method !== 'GET') {
        const text = await request.text();
        const body = text ? JSON.parse(text) : undefined;
        writes.push({ method: request.method, path, body });
        if (request.method === 'PUT')
          linkedinUrl = 'https://www.linkedin.com/in/example-person';
        if (request.method === 'DELETE') linkedinUrl = null;
      }
      return Response.json({
        id: 'contact-1',
        name: 'Example person',
        email: 'person@example.com',
        companyId: null,
        linkedinUrl,
        hidden: false,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-02T00:00:00Z',
        firstInteraction: '2026-10-01T00:00:00Z',
        lastInteraction: '2026-10-01T00:00:00Z',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { storage: 'https://storage.test' },
  });
  const contact = macro.crm.contactById('contact-1');

  expect(await contact.linkedinUrl()).toBeUndefined();
  await contact.setLinkedinUrl('linkedin.com/in/example-person/');
  expect(await contact.linkedinUrl()).toBe(
    'https://www.linkedin.com/in/example-person',
  );
  await contact.clearLinkedinUrl();
  expect(await contact.linkedinUrl()).toBeUndefined();
  expect(writes).toEqual([
    {
      method: 'PUT',
      path: '/crm/contacts/contact-1/linkedin',
      body: { url: 'linkedin.com/in/example-person/' },
    },
    {
      method: 'DELETE',
      path: '/crm/contacts/contact-1/linkedin',
      body: undefined,
    },
  ]);
});

test('a role is set and cleared on its own route and read back trimmed', async () => {
  const writes: { method: string; path: string; body: unknown }[] = [];
  let role: string | null = null;
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (request.method !== 'GET') {
        const text = await request.text();
        const body = text ? JSON.parse(text) : undefined;
        writes.push({ method: request.method, path, body });
        if (request.method === 'PUT') role = body.role.trim();
        if (request.method === 'DELETE') role = null;
      }
      return Response.json({
        id: 'contact-1',
        name: 'Example person',
        email: 'person@example.com',
        companyId: null,
        role,
        hidden: false,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-02T00:00:00Z',
        firstInteraction: '2026-10-01T00:00:00Z',
        lastInteraction: '2026-10-01T00:00:00Z',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { storage: 'https://storage.test' },
  });
  const contact = macro.crm.contactById('contact-1');

  expect(await contact.role()).toBeUndefined();
  await contact.setRole(' Owner ');
  expect(await contact.role()).toBe('Owner');
  await contact.clearRole();
  expect(await contact.role()).toBeUndefined();
  expect(writes).toEqual([
    {
      method: 'PUT',
      path: '/crm/contacts/contact-1/role',
      body: { role: ' Owner ' },
    },
    {
      method: 'DELETE',
      path: '/crm/contacts/contact-1/role',
      body: undefined,
    },
  ]);
});

test('phone replacements refresh the contact and a refused write preserves its numbers', async () => {
  let phones: { phone: string; formatted: string }[] = [];
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (request.method === 'PUT') {
        if (path !== '/crm/contacts/contact-1/phones')
          return new Response(null, { status: 404 });
        const body = (await request.json()) as { phones: string[] };
        if (body.phones.some((phone) => !phone.startsWith('+')))
          return Response.json(
            { message: 'Include a country code' },
            { status: 400 },
          );
        phones = body.phones.map((phone) => ({
          phone,
          formatted:
            phone === '+12025550143' ? '+1 202-555-0143' : '+1 202-555-0144',
        }));
      }
      return Response.json({
        id: 'contact-1',
        name: 'Example person',
        email: 'person@example.com',
        companyId: null,
        phones,
        hidden: false,
        createdAt: '2026-10-01T00:00:00Z',
        updatedAt: '2026-10-02T00:00:00Z',
        firstInteraction: '2026-10-01T00:00:00Z',
        lastInteraction: '2026-10-01T00:00:00Z',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const contact = new Macro({
    token: 'token',
    hosts: { storage: 'https://storage.test' },
  }).crm.contactById('contact-1');
  expect(await contact.phones()).toEqual([]);
  await contact.setPhones(['+12025550143']);
  expect(await contact.phones()).toEqual([
    { phone: '+12025550143', formatted: '+1 202-555-0143' },
  ]);
  await expect(contact.setPhones(['2025550143'])).rejects.toThrow();
  expect(await contact.readPhones()).toEqual(await contact.phones());
  await contact.setPhones(['+12025550144']);
  expect((await contact.phones())[0].phone).toBe('+12025550144');
  await contact.clearPhones();
  expect(await contact.phones()).toEqual([]);
});
