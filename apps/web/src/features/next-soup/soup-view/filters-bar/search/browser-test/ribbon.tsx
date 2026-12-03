// The Search view's ribbon in a split's real toolbar, under a field that
// holds the search text, over the app's styles and the Macro light theme.
// `?width=` sets the split's width in px and `?q=` the field's text.
import '@app/index.css';
import { createPriorityCollapseController } from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import type { SearchOperatorBinding } from '@app/features/next-soup/core/search-operators';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { SplitToolbar } from '@components/app/split-layout/components/SplitToolbar';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { Panel } from '@ui';
import { createSignal } from 'solid-js';
import { createMutable } from 'solid-js/store';
import { render } from 'solid-js/web';
import { SearchRibbonBar } from '../search-ribbon';

document.documentElement.dataset.themeLight = 'true';
for (const [token, value] of Object.entries(macroLightTheme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}

const params = new URLSearchParams(location.search);
const width = Number(params.get('width') ?? 900);
const [text, setText] = createSignal(params.get('q') ?? 'launch');
const bindings = (): SearchOperatorBinding[] => [];
let field!: HTMLInputElement;

const collapse = createPriorityCollapseController();
// The toolbar and the ribbon read only these from their split.
const panel = {
  layoutRefs: createMutable<SplitPanelContextType['layoutRefs']>({}),
  toolbarCollapser: collapse.collapser,
} as SplitPanelContextType;

render(
  () => (
    <SplitPanelContext.Provider value={panel}>
      <div class="bg-panel" style={{ width: `${width}px` }} data-split>
        <div class="p-2">
          <input
            ref={field}
            aria-label="Search"
            class="w-full border p-1"
            value={text()}
            onInput={(event) => setText(event.currentTarget.value)}
          />
        </div>
        <Panel.Toolbar class="items-start overflow-visible border-b-0">
          <SplitToolbar
            ref={() => undefined}
            collapseController={collapse}
            onContentChange={() => {}}
          />
        </Panel.Toolbar>
        <SearchRibbonBar
          field={{
            searchText: text,
            setSearchText: setText,
            searchBindings: bindings,
            focusSearchField: () => field.focus(),
          }}
        />
      </div>
    </SplitPanelContext.Provider>
  ),
  document.getElementById('root')!
);
