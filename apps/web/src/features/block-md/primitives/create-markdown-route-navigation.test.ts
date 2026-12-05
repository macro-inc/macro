import { describe, expect, it } from 'vitest';
import { markdownRouteLocation } from './create-markdown-route-navigation';

const search = (fields: Partial<Record<string, string>>) => ({
  documentId: '',
  nodeId: '',
  commentId: '',
  ...fields,
});

describe('markdownRouteLocation', () => {
  it('opens the comment a route names for this document', () => {
    expect(
      markdownRouteLocation(
        search({ documentId: 'doc', commentId: 'comment' }),
        'doc'
      )
    ).toEqual({ comment_id: 'comment' });
  });

  it('keeps a search hit to its place', () => {
    expect(
      markdownRouteLocation(
        search({ documentId: 'doc', nodeId: 'node' }),
        'doc'
      )
    ).toEqual({ node_id: 'node' });
  });

  it('leaves a request for another document alone', () => {
    expect(
      markdownRouteLocation(
        search({ documentId: 'other', commentId: 'comment' }),
        'doc'
      )
    ).toBeUndefined();
  });

  it('asks for nothing when the route names no place', () => {
    expect(markdownRouteLocation(search({}), 'doc')).toBeUndefined();
  });
});
