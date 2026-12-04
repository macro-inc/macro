import { describe, expect, it } from 'vitest';
import { collapseBreadcrumbs } from './breadcrumbs';

describe('collapseBreadcrumbs', () => {
  it('collapses deep breadcrumbs while preserving root and trailing segments', () => {
    expect(collapseBreadcrumbs(['Root', 'A', 'B'], 4)).toEqual({
      leading: ['Root', 'A', 'B'],
      hidden: [],
      trailing: [],
    });

    expect(collapseBreadcrumbs(['Root', 'A', 'B', 'C', 'D', 'E'], 4)).toEqual({
      leading: ['Root'],
      hidden: ['A', 'B'],
      trailing: ['C', 'D', 'E'],
    });
  });
});
