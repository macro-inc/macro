import { describe, expect, it } from 'vitest';
import type { PropertyOption } from '../types';
import { withoutCopiedStatuses } from './select-options';

const option = (id: string, source?: string): PropertyOption => ({
  id,
  property_definition_id: 'status',
  display_order: 0,
  value: { type: 'string', value: id },
  color: null,
  ...(source ? { source_option_id: source } : {}),
  created_at: '',
  updated_at: '',
});

describe('withoutCopiedStatuses', () => {
  it('lists a copy in place of its built-in', () => {
    const listed = withoutCopiedStatuses([
      option('done'),
      option('shipped', 'done'),
      option('todo'),
    ]);
    expect(listed.map((status) => status.id)).toEqual(['shipped', 'todo']);
  });

  it('keeps a built-in the value holds', () => {
    const listed = withoutCopiedStatuses(
      [option('done'), option('shipped', 'done')],
      ['done']
    );
    expect(listed.map((status) => status.id)).toEqual(['done', 'shipped']);
  });
});
