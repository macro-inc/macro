import '@fontsource-variable/inter';
import '@app/index.css';
import '@block-pdf/component/block.css';
import { SimpleSearch } from '@block-pdf/component/SimpleSearch';
import {
  PdfViewerProvider,
  usePdfViewer,
} from '@block-pdf/context/pdf-viewer-context';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { PdfDetailFrame } from '../components/pdf-detail-frame';

/** A phone pane's floating header, which the pane reserves as `--mobile-content-inset-top`. */
const HEADER = 53;

function ToolbarButton(props: { label: string }) {
  const [tapped, setTapped] = createSignal(false);
  return (
    <button
      type="button"
      aria-label={props.label}
      aria-pressed={tapped()}
      class="grid size-9 place-items-center"
      onClick={() => setTapped(true)}
    >
      {props.label[0]}
    </button>
  );
}

/**
 * Drive's PDF view in a touch pane, laid out as the app lays it out: the
 * pane's header floats over the top as islands (the file's name on the left,
 * its actions on the right), and the frame holds the toolbar row (page
 * number, markup tools, the tabs toggle) over a viewer whose scroller pads
 * for the header with the PDF block's own stylesheet. The find bar floats
 * over the viewer as it does in the app; no document is loaded.
 */
function Pane() {
  const pdfViewer = usePdfViewer();
  return (
    <div
      class="relative h-screen"
      style={{
        '--mobile-content-inset-top': isTouchDevice()
          ? `${HEADER}px`
          : undefined,
      }}
    >
      <Show when={isTouchDevice()}>
        <div
          data-testid="touch-header"
          class="pointer-events-none absolute inset-x-0 top-0 z-30 flex items-center justify-between px-3"
          style={{ height: `${HEADER}px` }}
        >
          <button
            type="button"
            class="pointer-events-auto h-11 w-28 rounded-full bg-panel"
          >
            SAFE
          </button>
          <div class="pointer-events-auto flex gap-2">
            <button
              type="button"
              aria-label="Ask Macro"
              class="h-11 w-14 rounded-full bg-panel"
            />
            <button
              type="button"
              aria-label="Show details"
              class="size-11 rounded-full bg-panel"
            />
          </div>
        </div>
      </Show>
      <div
        ref={pdfViewer.setRootElement}
        class="flex size-full flex-col overflow-hidden overscroll-none"
      >
        <PdfDetailFrame
          showToolbar
          toolbar={
            <>
              <input aria-label="Page" value="1" class="w-10" />
              <ToolbarButton label="Text Box" />
              <ToolbarButton label="Signature" />
              <ToolbarButton label="Comment" />
              <div class="ml-auto">
                <ToolbarButton label="Show Tabs" />
              </div>
            </>
          }
        >
          <div class="relative flex size-full justify-end overflow-visible">
            <SimpleSearch />
            <div
              class="pdfViewerContainer size-full overflow-auto"
              tabIndex={0}
            >
              <For each={[1, 2, 3]}>
                {(page) => (
                  <div
                    data-page-number={page}
                    tabIndex={-1}
                    class="m-4 h-[1000px] bg-surface"
                  >
                    Page {page} of the agreement
                  </div>
                )}
              </For>
            </div>
          </div>
        </PdfDetailFrame>
      </div>
    </div>
  );
}

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const root = document.getElementById('root');
if (root) {
  render(
    () => (
      <PdfViewerProvider>
        <Pane />
      </PdfViewerProvider>
    ),
    root
  );
}
