import { describe, expect, it } from 'vitest';
import {
  confirmThirdPartyConnect,
  isThirdParty,
  sourceHint,
  sourceName,
  sourceNotice,
} from './connection-source';

describe('connection sources', () => {
  it('name everything Macro runs Macro, third parties by name, added servers Custom', () => {
    expect(sourceName('macro')).toBe('Macro');
    expect(sourceName('nango')).toBe('Nango');
    expect(sourceName('pipedream')).toBe('Pipedream');
    expect(sourceName('composio')).toBe('Composio');
    expect(sourceName('custom', { app: 'Wiki', host: 'mcp.example.com' })).toBe(
      'Custom'
    );
  });

  it('name a catalog app reached at its own server Direct, never Custom', () => {
    expect(sourceName('custom')).toBe('Direct');
    expect(sourceName('custom', { app: 'Linear' })).toBe('Direct');
  });

  it('count only third-party services as third parties', () => {
    expect(isThirdParty('macro')).toBe(false);
    expect(isThirdParty('custom')).toBe(false);
    expect(isThirdParty(undefined)).toBe(false);
    expect(isThirdParty('nango')).toBe(true);
    expect(isThirdParty('pipedream')).toBe(true);
    expect(isThirdParty('composio')).toBe(true);
  });

  it('treat a source newer than this build as a third party, by its own name', () => {
    // A wire value this build has no name for.
    const newer = JSON.parse('"someday"');
    expect(isThirdParty(newer)).toBe(true);
    expect(sourceName(newer)).toBe('someday');
    expect(sourceNotice(newer, { app: 'X' })?.body).toContain('someday');
  });

  it('give Macro’s own no notice, a third party its stored-by notice', () => {
    expect(sourceNotice('macro', { app: 'GitHub' })).toBeUndefined();
    expect(sourceNotice('macro', { app: 'Linear' })).toBeUndefined();
    const nango = sourceNotice('nango', { app: 'HubSpot' });
    expect(nango?.title).toContain('Nango');
    expect(nango?.body).toContain('HubSpot');
    expect(nango?.body).toContain('Nango');
  });

  it('tell a custom server apart, naming its address or the app’s own server', () => {
    const server = sourceNotice('custom', {
      app: 'Wiki',
      host: 'mcp.example.com',
    });
    expect(server?.title).not.toBe(
      sourceNotice('nango', { app: 'Wiki' })?.title
    );
    expect(server?.body).toContain('mcp.example.com');
    expect(server?.body).toContain('You added this server yourself');
  });

  it('never tell a user they added a catalog app reached at its own server', () => {
    const vendor = sourceNotice('custom', { app: 'Linear' });
    expect(vendor?.body).toContain('Linear');
    expect(vendor?.body).not.toContain('yourself');
    expect(vendor?.title).not.toBe(
      sourceNotice('custom', { app: 'Wiki', host: 'mcp.example.com' })?.title
    );
    expect(sourceHint('custom', { app: 'Linear' })).not.toContain('yourself');
  });

  it('hint who serves Macro’s own, and the notice for the rest', () => {
    expect(sourceHint('macro', { app: 'Linear' })).toBe('Served by Macro');
    const notice = sourceNotice('nango', { app: 'HubSpot' });
    expect(sourceHint('nango', { app: 'HubSpot' })).toBe(
      `${notice?.title}. ${notice?.body}`
    );
  });

  it('go straight on to connect anything but a third party', async () => {
    for (const source of ['macro', 'custom'] as const) {
      await expect(
        confirmThirdPartyConnect(source, { app: 'Linear' })
      ).resolves.toBe(true);
    }
    await expect(
      confirmThirdPartyConnect(undefined, { app: 'Linear' })
    ).resolves.toBe(true);
  });
});
