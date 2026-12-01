/**
 * @vitest-environment jsdom
 */

import { fireEvent, render, screen } from '@solidjs/testing-library';
import { expect, it, vi } from 'vitest';
import type { EntityData } from '../types/entity';
import { ContentHits } from './content-hits';

vi.mock('./search-content-hit-row', () => ({
  SearchContentHitRow: (props: { hit: { content: string } }) => (
    <div data-testid="hit">{props.hit.content}</div>
  ),
}));

const hit = (content: string) => ({
  type: 'md',
  content,
  location: { type: 'md', nodeId: content },
});

it('folds the other matches under a translated count, and shows less again', () => {
  const entity = {
    type: 'document',
    id: 'd1',
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: [hit('first'), hit('second'), hit('third')],
      source: 'service',
    },
  } as unknown as EntityData;
  render(() => <ContentHits entity={entity} />);

  expect(screen.getAllByTestId('hit').map((row) => row.textContent)).toEqual([
    'first',
  ]);
  fireEvent.click(screen.getByRole('button', { name: 'Show 2 more matches' }));
  expect(screen.getAllByTestId('hit')).toHaveLength(3);
  expect(screen.getByRole('button', { name: 'Show less' })).toBeTruthy();
});

it('counts every match when none is shown under the name', () => {
  const entity = {
    type: 'document',
    id: 'd2',
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: [hit('first'), hit('second'), hit('third')],
      source: 'service',
    },
  } as unknown as EntityData;
  render(() => <ContentHits entity={entity} visibleCount={0} />);

  expect(screen.queryAllByTestId('hit')).toHaveLength(0);
  expect(screen.getByRole('button', { name: 'Show 3 matches' })).toBeTruthy();
});
