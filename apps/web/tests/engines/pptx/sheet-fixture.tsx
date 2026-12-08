/**
 * The ribbon's phone sheet (`RibbonSheet`) with a split command, as the
 * phone More and Insert sheets show New slide: what each tap ran is kept in
 * `window.sheetRuns` for tests.
 */

import '@fontsource-variable/inter';
import '../../../src/index.css';
import Plus from '@icon/system/regular/plus.svg';
import { render } from 'solid-js/web';
import {
  PopoverItem,
  RibbonSheet,
  RibbonSplitButton,
} from '../../../src/features/block-pptx/components/ribbon/controls';

declare global {
  interface Window {
    sheetRuns: string[];
  }
}
window.sheetRuns = [];
const run = (what: string) => window.sheetRuns.push(what);

render(
  () => (
    <div class="w-[390px] bg-panel p-4">
      <RibbonSheet>
        <div class="grid grid-cols-4 gap-2">
          <RibbonSplitButton
            label="New slide"
            icon={<Plus />}
            testId="pptx-new-slide"
            menuLabel="New slide with layout"
            menuTestId="pptx-new-slide-layout"
            onClick={() => run('new slide')}
          >
            {(close) => (
              <>
                <PopoverItem
                  label="Title Slide"
                  onClick={() => {
                    close();
                    run('layout: Title Slide');
                  }}
                />
                <PopoverItem
                  label="Title and Content"
                  onClick={() => {
                    close();
                    run('layout: Title and Content');
                  }}
                />
              </>
            )}
          </RibbonSplitButton>
        </div>
      </RibbonSheet>
    </div>
  ),
  document.getElementById('root')!
);
