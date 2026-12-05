import { describe, expect, it } from 'vitest';
import { composerTaskResults } from './composer-task-results';

const task = (id: string, title: string, closed = false) => ({
  id,
  title,
  closed,
});

describe('composerTaskResults', () => {
  const proposal = task('a', 'Write the Northwind proposal');
  const review = task('b', 'Review budget');
  const closedProposal = task('c', 'Northwind kickoff notes', true);
  const teammates = task('d', 'Northwind pricing sheet');

  it('lists my open tasks, in their order, before typing', () => {
    expect(
      composerTaskResults([proposal, review, closedProposal], [teammates], '')
    ).toEqual([proposal, review]);
  });

  it('puts my matching tasks before the other tasks the search found', () => {
    expect(
      composerTaskResults(
        [review, proposal],
        [teammates, proposal, closedProposal],
        'northwind'
      )
    ).toEqual([proposal, teammates]);
  });

  it('stops at the limit', () => {
    expect(
      composerTaskResults([proposal, review], [teammates], 'r', 2)
    ).toEqual([proposal, review]);
  });
});
