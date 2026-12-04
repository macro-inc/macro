import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { SimpleSearch } from '../component/SimpleSearch';
import { PdfViewerProvider, usePdfViewer } from '../context/pdf-viewer-context';

/** The height of a phone pane's floating top bar, which it reserves as `--mobile-content-inset-top`. */
const TOUCH_TOP_BAR = 53;

/**
 * The PDF's find bar over a viewer laid out as the real one is: the bar
 * floats over a tabbable scroller of pages that each take the focus when
 * clicked. No document is loaded, so a search finds nothing; the bar opens
 * and closes as it does over one. On touch the pane's top bar floats over
 * the viewer, as it does when a PDF opens from Home or Search.
 */
function Viewer() {
  const pdfViewer = usePdfViewer();
  return (
    <div
      ref={pdfViewer.setRootElement}
      style={{
        height: '100vh',
        position: 'relative',
        '--mobile-content-inset-top': isTouchDevice()
          ? `${TOUCH_TOP_BAR}px`
          : undefined,
      }}
    >
      <Show when={isTouchDevice()}>
        <div
          data-testid="touch-top-bar"
          style={{
            position: 'absolute',
            inset: `0 0 auto 0`,
            height: `${TOUCH_TOP_BAR}px`,
            'z-index': 30,
            display: 'flex',
            'justify-content': 'flex-end',
            'align-items': 'center',
            padding: '0 12px',
          }}
        >
          <button type="button" aria-label="Show details">
            i
          </button>
        </div>
      </Show>
      <SimpleSearch />
      <div
        class="pdfViewerContainer"
        tabIndex={0}
        style={{ height: '100%', overflow: 'auto' }}
      >
        <For each={[1, 2, 3, 4]}>
          {(page) => (
            <div
              data-page-number={page}
              tabIndex={-1}
              style={{ height: '1000px', margin: '16px', background: '#fff' }}
            >
              Page {page} of the agreement
            </div>
          )}
        </For>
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
        <Viewer />
      </PdfViewerProvider>
    ),
    root
  );
}
