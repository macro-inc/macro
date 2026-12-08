import { afterEach, expect, test } from 'bun:test';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});
test('member access uses fresh reads and the admin patch without changing contribution settings', async () => {
  let allowed = true;
  let forbidden = false;
  const writes: unknown[] = [];
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (path === '/crm/member-access')
        return Response.json({ team_id: 'team-1', allowed });
      if (request.method === 'PATCH') {
        const body = await request.json();
        writes.push(body);
        if (forbidden)
          return Response.json({ message: 'Forbidden' }, { status: 403 });
        allowed = body.member_crm_access.enabled;
        return Response.json(null);
      }
      return Response.json({
        team: { id: 'team-1' },
        members: [
          { user_id: 'member-1', role: 'member' },
          { user_id: 'owner-1', role: 'owner' },
        ],
        crm_member_access: { 'member-1': allowed, 'owner-1': true },
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: { auth: 'https://auth.test', storage: 'https://storage.test' },
  });
  const team = macro.teams.byId('team-1');
  const member = macro.users.byId('member-1');
  for (const enabled of [true, false, true]) {
    await team.setMemberCrmAccess(member, enabled);
    expect((await macro.crm.access()).allowed).toBe(enabled);
    expect((await team.members()).map((entry) => entry.crmAccess)).toEqual([
      enabled,
      true,
    ]);
  }
  expect(writes).toEqual(
    [true, false, true].map((enabled) => ({
      member_crm_access: { user_id: 'member-1', enabled },
    })),
  );
  forbidden = true;
  await expect(team.setMemberCrmAccess(member, false)).rejects.toThrow();
  expect((await macro.crm.access()).allowed).toBe(true);
});

test('company logo changes use uploads, server URL imports and automatic reset with detail invalidation', async () => {
  const writes: unknown[] = [];
  let customLogoFileId: string | null = null;
  let denied = false;
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (path.startsWith('/api/file/metadata/'))
        return Response.json({ is_uploaded: true });
      if (denied)
        return Response.json({ message: 'Forbidden' }, { status: 403 });
      if (request.method === 'PUT') {
        expect(path).toBe('/crm/companies/company-1/logo');
        const body = await request.json();
        writes.push(body);
        customLogoFileId =
          body.source === 'automatic'
            ? null
            : body.source === 'file'
              ? body.fileId
              : 'imported-logo';
        return new Response(null, { status: 204 });
      }
      return Response.json({
        id: 'company-1',
        name: 'Example company',
        customLogoFileId,
        iconUrl: customLogoFileId
          ? `https://static.test/file/${customLogoFileId}`
          : 'https://example.com/automatic.png',
      });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: {
      storage: 'https://storage.test',
      'static-files': 'https://static.test',
    },
  });
  const company = macro.crm.companyById('company-1');
  expect(await company.customLogo()).toBeUndefined();
  await company.setLogo(macro.images.byId('uploaded-logo'));
  expect((await company.customLogo())?.id).toBe('uploaded-logo');
  await company.setLogoFromUrl('https://example.com/logo.png');
  expect(await company.logoUrl()).toBe(
    'https://static.test/file/imported-logo',
  );
  await company.resetLogo();
  expect(await company.customLogo()).toBeUndefined();
  expect(await company.logoUrl()).toBe('https://example.com/automatic.png');
  expect(writes).toEqual([
    { source: 'file', fileId: 'uploaded-logo' },
    { source: 'public_url', url: 'https://example.com/logo.png' },
    { source: 'automatic' },
  ]);
  denied = true;
  await expect(
    company.setLogoFromUrl('https://example.com/denied.png'),
  ).rejects.toThrow();
  await expect(macro.crm.companyById('company-2').logoUrl()).rejects.toThrow();
});

test('setLogo keeps polling when static-file metadata returns 404 before upload visibility', async () => {
  let metadataCalls = 0;
  const writes: unknown[] = [];
  globalThis.fetch = Object.assign(
    async (input: RequestInfo | URL) => {
      const request = input instanceof Request ? input : new Request(input);
      const path = new URL(request.url).pathname;
      if (path.startsWith('/api/file/metadata/')) {
        metadataCalls += 1;
        if (metadataCalls === 1)
          return new Response('could not find metadata by id', { status: 404 });
        if (metadataCalls === 2) return Response.json({ is_uploaded: false });
        return Response.json({ is_uploaded: true });
      }
      if (request.method === 'PUT') {
        writes.push(await request.json());
        return new Response(null, { status: 204 });
      }
      return Response.json({ message: 'unexpected' }, { status: 500 });
    },
    { preconnect: originalFetch.preconnect },
  );
  const macro = new Macro({
    token: 'token',
    hosts: {
      storage: 'https://storage.test',
      'static-files': 'https://static.test',
    },
  });
  await macro.crm
    .companyById('company-1')
    .setLogo(macro.images.byId('eventual-logo'));
  expect(metadataCalls).toBe(3);
  expect(writes).toEqual([{ source: 'file', fileId: 'eventual-logo' }]);

  let errorCalls = 0;
  globalThis.fetch = Object.assign(
    async () => {
      errorCalls += 1;
      return new Response('internal server error', { status: 500 });
    },
    { preconnect: originalFetch.preconnect },
  );
  await expect(
    macro.crm
      .companyById('company-1')
      .setLogo(macro.images.byId('broken-logo')),
  ).rejects.toThrow();
  expect(errorCalls).toBe(1);
});
