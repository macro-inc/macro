import { describe, expect, it } from 'vitest';
import {
  decodeEmbedSettings,
  decodePropDeclarations,
  encodeEmbedSettings,
  propsForPage,
  sceneForPage,
} from './embed-settings';

describe('embed settings in blockParams', () => {
  it('reads an embed that sets nothing as the main page with its title', () => {
    expect(decodeEmbedSettings(undefined)).toEqual({
      scene: undefined,
      props: {},
      showTitle: true,
    });
    expect(decodeEmbedSettings({})).toEqual({
      scene: undefined,
      props: {},
      showTitle: true,
    });
  });

  it('round-trips a scene, props and a hidden title', () => {
    const blockParams = encodeEmbedSettings(undefined, {
      scene: 'pipeline',
      props: { account: 'acc-1', limit: 5, compact: true },
      showTitle: false,
    });
    expect(blockParams).toEqual({
      scene: 'pipeline',
      props: '{"account":"acc-1","limit":5,"compact":true}',
      title: 'hidden',
    });
    expect(decodeEmbedSettings(blockParams)).toEqual({
      scene: 'pipeline',
      props: { account: 'acc-1', limit: 5, compact: true },
      showTitle: false,
    });
  });

  it('stores nothing for defaults and keeps keys it does not own', () => {
    expect(
      encodeEmbedSettings(
        { scene: 'old', props: '{"a":1}', title: 'hidden', other: 'kept' },
        { scene: undefined, props: {}, showTitle: true }
      )
    ).toEqual({ other: 'kept' });
  });

  it('ignores props that are not a JSON object of plain values', () => {
    expect(decodeEmbedSettings({ props: 'not json' }).props).toEqual({});
    expect(decodeEmbedSettings({ props: '[1, 2]' }).props).toEqual({});
    expect(decodeEmbedSettings({ props: 'null' }).props).toEqual({});
    expect(
      decodeEmbedSettings({
        props: '{"ok":"yes","nested":{"a":1},"list":[1],"none":null}',
      }).props
    ).toEqual({ ok: 'yes' });
  });
});

describe('prop declarations', () => {
  it('reads each declared type and skips ones it does not know', () => {
    expect(
      decodePropDeclarations({
        title: { type: 'string' },
        limit: { type: 'number' },
        compact: { type: 'boolean' },
        account: { type: 'entity', entityType: 'project' },
        later: { type: 'date' },
        broken: 'string',
        untyped: { type: 'entity' },
      })
    ).toEqual([
      { name: 'title', type: 'string' },
      { name: 'limit', type: 'number' },
      { name: 'compact', type: 'boolean' },
      { name: 'account', type: 'entity', entityType: 'project' },
    ]);
  });

  it('passes the page only declared props of their declared type', () => {
    const declarations = decodePropDeclarations({
      title: { type: 'string' },
      limit: { type: 'number' },
      compact: { type: 'boolean' },
      account: { type: 'entity', entityType: 'project' },
    });
    expect(
      propsForPage(declarations, {
        title: 'Deals',
        limit: '5',
        compact: true,
        account: 'proj-1',
        removed: 'from an older version',
      })
    ).toEqual({ title: 'Deals', compact: true, account: 'proj-1' });
  });

  it('drops an entity prop without an id', () => {
    const declarations = decodePropDeclarations({
      account: { type: 'entity', entityType: 'project' },
    });
    expect(propsForPage(declarations, { account: ' ' })).toEqual({});
    expect(propsForPage(declarations, { account: 3 })).toEqual({});
  });
});

describe('scene for the page', () => {
  const scenes = [{ id: 'pipeline' }, { id: 'forecast' }];

  it('opens a scene the version has', () => {
    expect(sceneForPage(scenes, 'forecast')).toBe('forecast');
  });

  it('opens the main page for a scene a newer version removed', () => {
    expect(sceneForPage(scenes, 'gone')).toBeUndefined();
    expect(sceneForPage(scenes, undefined)).toBeUndefined();
  });
});
