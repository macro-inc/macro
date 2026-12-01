import { afterEach, expect, it, vi } from 'vitest';
import { buildTaggedItemsSplitContent } from './tagNavigation';

const mocks = vi.hoisted(() => ({ typedSearch: true }));
vi.mock('@core/constant/featureFlags', async (importOriginal) => {
  const actual = await importOriginal<{
    isFeatureEnabled: (flag: object) => boolean;
  }>();
  return {
    ...actual,
    isFeatureEnabled: (flag: { key?: string }) =>
      flag.key === 'enable-search-operators'
        ? mocks.typedSearch
        : actual.isFeatureEnabled(flag),
  };
});

afterEach(() => {
  mocks.typedSearch = true;
});

const TAG = {
  optionId: 'option-1',
  propertyDefinitionId: 'definition-1',
  label: 'Launch',
};

it('opens Search with the tag in its field with typed search', () => {
  const content = buildTaggedItemsSplitContent(TAG);
  expect(content).toMatchObject({
    type: 'component',
    id: 'search',
    state: { 'search.text': 'tag:Launch' },
  });
  expect(content.state).not.toHaveProperty('search.filters');
});

it('opens Search filtered by the tag without typed search', () => {
  mocks.typedSearch = false;
  const content = buildTaggedItemsSplitContent(TAG);
  expect(content).toMatchObject({
    type: 'component',
    id: 'search',
    state: {
      'search.filters': {
        include: {
          tagFilters: [
            { propertyId: 'definition-1', type: 'select', value: 'option-1' },
          ],
          tagFilterMode: 'any',
        },
      },
    },
  });
  expect(content.state).not.toHaveProperty('search.text');
});
