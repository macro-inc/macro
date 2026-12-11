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
    expect(sourceName('custom')).toBe('Custom');
  });

  it('count only third-party services as third parties', () => {
    expect(isThirdParty('macro')).toBe(false);
    expect(isThirdParty('custom')).toBe(false);
    expect(isThirdParty(undefined)).toBe(false);
    expect(isThirdParty('nango')).toBe(true);
    expect(isThirdParty('pipedream')).toBe(true);
    expect(isThirdParty('composio')).toBe(true);
  });

  it('treat a source newer than this build as a third party, never showing its id', () => {
    // A wire value this build has no name for.
    const newer = JSON.parse('"someday"');
    expect(isThirdParty(newer)).toBe(true);
    expect(sourceName(newer)).toBe('Third party');
    const notice = sourceNotice(newer, { app: 'X' });
    expect(notice?.body).toContain('Third party');
    expect(`${notice?.title} ${notice?.body}`).not.toContain('someday');
    expect(sourceHint(newer, { app: 'X' })).not.toContain('someday');
  });

  it('never show a raw source id, even a legacy one', () => {
    for (const raw of ['native', 'macro_connect', 'someday']) {
      const source = JSON.parse(`"${raw}"`);
      expect(sourceName(source)).not.toContain(raw);
      expect(sourceHint(source, { app: 'X' })).not.toContain(raw);
    }
  });

  it('give Macro’s own no notice, a third party its stored-by notice', () => {
    expect(sourceNotice('macro', { app: 'GitHub' })).toBeUndefined();
    expect(sourceNotice('macro', { app: 'Linear' })).toBeUndefined();
    const nango = sourceNotice('nango', { app: 'HubSpot' });
    expect(nango?.title).toContain('Nango');
    expect(nango?.body).toContain('HubSpot');
    expect(nango?.body).toContain('Nango');
  });

  it('tell a server added by URL apart, naming its address', () => {
    const server = sourceNotice('custom', {
      app: 'Wiki',
      host: 'mcp.example.com',
    });
    expect(server?.title).not.toBe(
      sourceNotice('nango', { app: 'Wiki' })?.title
    );
    expect(server?.body).toContain('mcp.example.com');
    expect(server?.body).toContain('You added this server yourself');
    expect(
      sourceHint('custom', { app: 'Wiki', host: 'mcp.example.com' })
    ).toContain('You added this server yourself');
  });

  // Built-in vendor servers are Macro's own (`macro`); `custom` is only ever
  // a server the user added, on its row (with its host) or its detail page.
  it('says a custom server was added by the user, with or without its address', () => {
    const notice = sourceNotice('custom', { app: 'Wiki' });
    expect(notice?.body).toContain('You added this server yourself');
    expect(notice?.body).toContain('Wiki');
    expect(sourceNotice('macro', { app: 'Notion' })).toBeUndefined();
    expect(sourceHint('macro', { app: 'Notion' })).toBe('Served by Macro');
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
