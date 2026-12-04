import type { Link as EmailLink } from '@service-email/generated/schemas';
import { describe, expect, it } from 'vitest';
import {
  finishedRemovals,
  usableLinks,
  withInboxRemoved,
} from './link-removal';

const VIEWER = 'macro|self';

const link = (
  id: string,
  fields: Partial<Pick<EmailLink, 'macro_id' | 'removing'>> = {}
): EmailLink =>
  ({
    id,
    macro_id: VIEWER,
    email_address: `${id}@example.com`,
    ...fields,
  }) as EmailLink;

const ids = (links: readonly EmailLink[]) => links.map((it) => it.id);

describe('usableLinks', () => {
  it('leaves out an inbox being removed', () => {
    expect(
      ids(usableLinks([link('a', { removing: true }), link('b')]))
    ).toEqual(['b']);
  });

  it('keeps an inbox from a server that does not report removal', () => {
    expect(
      ids(usableLinks([link('a'), link('b', { removing: false })]))
    ).toEqual(['a', 'b']);
  });
});

describe('finishedRemovals', () => {
  it('names a removing inbox once it is no longer listed', () => {
    const previous = { links: [link('a', { removing: true }), link('b')] };
    expect(ids(finishedRemovals(previous, { links: [link('b')] }))).toEqual([
      'a',
    ]);
  });

  it('names nothing while the inbox is still listed as removing', () => {
    const previous = { links: [link('a', { removing: true })] };
    expect(finishedRemovals(previous, previous)).toEqual([]);
  });

  it('names nothing for an inbox that leaves without being removed', () => {
    const previous = { links: [link('a'), link('b')] };
    expect(finishedRemovals(previous, { links: [link('b')] })).toEqual([]);
  });

  it('names nothing on the first read', () => {
    expect(finishedRemovals(undefined, { links: [] })).toEqual([]);
  });
});

describe('withInboxRemoved', () => {
  it('marks the viewer’s own inbox as removing', () => {
    const next = withInboxRemoved([link('a'), link('b')], 'a', VIEWER);
    expect(next).toEqual([link('a', { removing: true }), link('b')]);
  });

  it('drops an inbox shared with the viewer', () => {
    const shared = link('shared', { macro_id: 'macro|owner' });
    expect(
      ids(withInboxRemoved([link('a'), shared], 'shared', VIEWER))
    ).toEqual(['a']);
  });

  it('leaves the list alone when the inbox is not in it', () => {
    const links = [link('a')];
    expect(withInboxRemoved(links, 'missing', VIEWER)).toEqual(links);
  });
});
