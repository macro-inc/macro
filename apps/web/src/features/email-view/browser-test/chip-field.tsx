// A Mail filter's chip field, as the People field renders it, holding two
// addresses; no network.
import '@app/index.css';
import { ChipCombobox } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const [values, setValues] = createSignal([
  'ann@example.com',
  'bob@example.com',
]);

render(
  () => (
    <main class="w-96 p-6">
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
    </main>
  ),
  document.getElementById('root')!
);
