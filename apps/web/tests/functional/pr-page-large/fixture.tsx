import '../../../src/index.css';
import { PrDetailsColumn } from '@app/features/block-pr/views/shared/pr-details';
import { PrLargePreview } from '@app/features/block-pr/views/shared/pr-large-preview';
import { SamplePreview } from '@app/features/block-pr/views/shared/pr-page-preview';
import type { ChangesController } from '@app/features/changes/primitives/create-changes';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    /** The fixture's changes controller, for opening a file at a line. */
    prChanges?: ChangesController;
  }
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
/** The desktop details column of a pull request without checks. */
function NoChecksDetails() {
  return (
    <SamplePreview
      change={(page) => ({
        ...page,
        pullRequest: { ...page.pullRequest, checks: [] },
      })}
    >
      {(page) => (
        <div class="w-90 bg-panel">
          <PrDetailsColumn
            page={page()}
            onFile={() => undefined}
            onTask={() => undefined}
          />
        </div>
      )}
    </SamplePreview>
  );
}

const view = new URLSearchParams(location.search).get('view');
render(
  () =>
    view === 'details-no-checks' ? (
      <NoChecksDetails />
    ) : (
      <PrLargePreview
        ref={(changes) => {
          window.prChanges = changes;
        }}
      />
    ),
  root
);
