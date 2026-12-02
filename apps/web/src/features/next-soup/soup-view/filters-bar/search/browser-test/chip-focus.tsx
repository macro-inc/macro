// The Search view's filter row as SearchFilterControls lays it out: a Type
// chip and a Tags chip after a field to Tab from, over the app's styles and
// the Macro light theme (`?theme=dark` for the dark one).
import '@app/index.css';
import { macroDarkTheme } from '@app/features/theme/themes/macro-dark';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { render } from 'solid-js/web';
import { SearchFacetChip } from '../search-facet-chip';
import type { SearchFacetVM } from '../search-facets';

const dark = new URLSearchParams(location.search).get('theme') === 'dark';
const theme = dark ? macroDarkTheme : macroLightTheme;
document.documentElement.dataset.themeLight = String(!dark);
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
// Settled colours only: Button fades its background over 150 ms.
const still = document.createElement('style');
still.textContent = '* { transition-duration: 0s !important; }';
document.head.append(still);

const type = {
  id: 'type',
  label: 'Type',
  kind: 'single',
  values: () => [{ id: 'all', label: 'All' }],
  isDefault: () => true,
  reset: () => {},
  options: [
    { id: 'all', label: 'All' },
    { id: 'task', label: 'Tasks' },
  ],
  selectedId: () => 'all',
  onSelect: () => {},
} satisfies SearchFacetVM;

const tags = {
  id: 'tags',
  label: 'Tags',
  kind: 'multi',
  values: () => [{ id: 'any', label: 'Any tag' }],
  isDefault: () => true,
  reset: () => {},
  options: () => [
    { id: 'a', label: 'alpha' },
    { id: 'b', label: 'beta' },
  ],
  activeIds: () => [],
  onChange: () => {},
  placeholder: 'Filter by tag...',
} satisfies SearchFacetVM;

render(
  () => (
    <div class="flex flex-col gap-3 p-6 bg-panel">
      <input aria-label="Search" class="border p-1" />
      <div aria-label="Search filters" class="flex items-center gap-1.5">
        <SearchFacetChip facet={type} />
        <SearchFacetChip facet={tags} />
      </div>
    </div>
  ),
  document.getElementById('root')!
);
