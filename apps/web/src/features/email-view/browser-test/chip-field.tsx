// A Mail filter's chip field, as the People field renders it, holding two
// addresses; no network.
import '@app/index.css';
import { SearchableMultiSelectInline } from '@app/features/next-soup/soup-view/filters-bar/searchable-multi-select';
import { ChipCombobox } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const [values, setValues] = createSignal([
  'ann@example.com',
  'bob@example.com',
]);

function PeoplePicker() {
  const ann = { id: 'ann@example.com', label: 'ann@example.com' };
  const joann = { id: 'joann@example.com', label: 'joann@example.com' };
  const [selected, setSelected] = createSignal([ann.id, joann.id]);
  const [options, setOptions] = createSignal([ann, joann]);
  window.addEventListener('refresh-directory', () =>
    setOptions([joann, { ...ann, label: 'Ann (ann@example.com)' }])
  );
  return (
    <SearchableMultiSelectInline
      activeIds={selected}
      options={options}
      onChange={setSelected}
      createOption={(id) =>
        id.includes('@') ? { id, label: `Add ${id}` } : undefined
      }
    />
  );
}

render(
  () => (
    <main class="w-96 p-6">
      {location.search ? (
        <PeoplePicker />
      ) : (
        <ChipCombobox
          aria-label="People"
          values={values()}
          onChange={setValues}
          options={[]}
          parseValue={(text) => (text.includes('@') ? text.trim() : undefined)}
          addLabel={(value) => `Add ${value}`}
          removeLabel={(entry) => `Remove ${entry}`}
          portalScope="local"
        />
      )}
    </main>
  ),
  document.getElementById('root')!
);
