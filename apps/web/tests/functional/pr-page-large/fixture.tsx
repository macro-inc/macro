import '../../../src/index.css';
import { PrLargePreview } from '@app/features/block-pr/views/shared/pr-large-preview';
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
render(
  () => (
    <PrLargePreview
      ref={(changes) => {
        window.prChanges = changes;
      }}
    />
  ),
  root
);
