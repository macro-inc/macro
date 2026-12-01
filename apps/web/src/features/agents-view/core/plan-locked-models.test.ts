import { describe, expect, it } from 'vitest';
import { withPlanLockedModels } from './plan-locked-models';

const FREE_CATALOG = [
  { id: 'google/gemini-4-hydrogen', label: 'Gemini 4 Hydrogen' },
];

describe('withPlanLockedModels', () => {
  it('adds the paid models a free catalog leaves out, locked', () => {
    const options = withPlanLockedModels(FREE_CATALOG, false);
    expect(options[0]).toBe(FREE_CATALOG[0]);
    expect(options.filter((option) => !option.locked)).toEqual(FREE_CATALOG);
    expect(
      options.find((option) => option.id === 'anthropic/claude-opus-5-5')
    ).toEqual({
      id: 'anthropic/claude-opus-5-5',
      label: 'Opus 5.5',
      locked: true,
    });
    expect(
      options.some(
        (option) => option.id === 'google/gemini-4-hydrogen' && option.locked
      )
    ).toBe(false);
  });

  it('leaves a catalog with models beyond the free tier unchanged', () => {
    const ownKey = [
      { id: 'anthropic/claude-sonnet-5-5', label: 'Sonnet 5.5' },
      { id: 'anthropic/claude-opus-5-5', label: 'Opus 5.5' },
    ];
    expect(withPlanLockedModels(ownKey, false)).toBe(ownKey);
  });

  it('leaves a paid plan and an unloaded catalog unchanged', () => {
    expect(withPlanLockedModels(FREE_CATALOG, true)).toBe(FREE_CATALOG);
    const empty: typeof FREE_CATALOG = [];
    expect(withPlanLockedModels(empty, false)).toBe(empty);
  });
});
