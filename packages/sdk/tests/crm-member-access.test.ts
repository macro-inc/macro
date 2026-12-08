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
        throw new Error('setLogo must not poll static-file metadata');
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

test('images.upload followed by Company.setLogo sends the logo write directly without timers or metadata polling', async () => {
  const calls: string[] = [];
  const writes: unknown[] = [];
  const originalSetTimeout = globalThis.setTimeout;
  globalThis.setTimeout = Object.assign(
    (): never => {
      throw new Error('setTimeout is unavailable in ExecuteCode');
    },
    { __promisify__: originalSetTimeout.__promisify__ },
  );
  try {
    globalThis.fetch = Object.assign(
      async (input: RequestInfo | URL, init?: RequestInit) => {
        const request =
          input instanceof Request ? input : new Request(input, init);
        const path = new URL(request.url).pathname;
        calls.push(`${request.method} ${path}`);
        if (request.method === 'PUT' && path === '/api/file') {
          return Response.json({
            id: 'uploaded-logo-1',
            upload_url: 'https://static.test/upload/uploaded-logo-1',
            file_location: 'https://static.test/file/uploaded-logo-1',
          });
        }
        if (request.method === 'PUT' && path === '/upload/uploaded-logo-1') {
          return new Response(null, { status: 200 });
        }
        if (
          request.method === 'PUT' &&
          path === '/crm/companies/company-1/logo'
        ) {
          writes.push(await request.json());
          return new Response(null, { status: 204 });
        }
        return Response.json(
          { message: `unexpected ${path}` },
          { status: 500 },
        );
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
    const image = await macro.images.upload(
      new Uint8Array([0x89, 0x50, 0x4e, 0x47]),
      {
        fileName: 'logo.png',
        contentType: 'image/png',
      },
    );
    await macro.crm.companyById('company-1').setLogo(image);
    expect(calls).toEqual([
      'PUT /api/file',
      'PUT /upload/uploaded-logo-1',
      'PUT /crm/companies/company-1/logo',
    ]);
    expect(writes).toEqual([{ source: 'file', fileId: 'uploaded-logo-1' }]);
  } finally {
    globalThis.setTimeout = originalSetTimeout;
  }
});
