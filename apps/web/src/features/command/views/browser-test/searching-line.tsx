// Command-K's result list with rows already listed, over the app's styles.
// `window.setSearching` sets whether the typed search is still running, and
// `window.lineFrames` records, each frame the "Searching…" line is on screen,
// its opacity and the list's height.
import '@app/index.css';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import type { CommandMenuItem } from '../../useCommandItems';
import { CommandResults } from '../command-results';

declare global {
  interface Window {
    setSearching: (searching: boolean) => void;
    lineFrames: { at: number; opacity: number; listHeight: number }[];
  }
}

const [searching, setSearching] = createSignal(false);
window.setSearching = setSearching;
window.lineFrames = [];

const items = ['plan', 'notes', 'review'].map(
  (query): CommandMenuItem => ({
    id: `ask-ai-${query}`,
    kind: 'ask-ai',
    bucket: 'ask-ai',
    searchText: query,
    query,
    sortTimestamp: 0,
    timestamps: {},
  })
);

const sample = () => {
  const list = document.querySelector<HTMLElement>('[role="listbox"]');
  const line = list?.querySelector<HTMLElement>('p[role="status"]');
  if (list && line)
    window.lineFrames.push({
      at: performance.now(),
      opacity: Number(getComputedStyle(line).opacity),
      listHeight: list.getBoundingClientRect().height,
    });
  requestAnimationFrame(sample);
};
requestAnimationFrame(sample);

render(
  () => (
    <div class="w-[600px] p-6 bg-panel">
      <CommandResults
        items={items}
        selectedIndex={0}
        onSelect={() => {}}
        onItemMouseMove={() => {}}
        scrollSelectedIntoView={false}
        searching={searching()}
      />
    </div>
  ),
  document.getElementById('root')!
);
