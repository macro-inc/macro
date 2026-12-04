import { For } from 'solid-js';
import { render } from 'solid-js/web';
import { SimpleSearch } from '../component/SimpleSearch';
import { PdfViewerProvider, usePdfViewer } from '../context/pdf-viewer-context';

/**
 * The PDF's find bar over a viewer laid out as the real one is: the bar
 * floats over a tabbable scroller of pages that each take the focus when
 * clicked. No document is loaded, so a search finds nothing; the bar opens
 * and closes as it does over one.
 */
function Viewer() {
  const pdfViewer = usePdfViewer();
  return (
    <div
      ref={pdfViewer.setRootElement}
      style={{ height: '100vh', position: 'relative' }}
    >
      <div style={{ position: 'absolute', top: '16px', right: '16px' }}>
        <SimpleSearch />
      </div>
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
