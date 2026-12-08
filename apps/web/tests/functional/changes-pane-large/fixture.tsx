import '../../../src/index.css';
import { largeSampleChanges } from '@app/features/block-pr/data/pr-page-large-sample';
import { ChangesControllerProvider } from '@app/features/changes/context/changes-controller';
import { gallerySummary } from '@app/features/changes/debug/gallery-fixture';
import { createLocalPaneViewState } from '@app/features/changes/pane-view-state';
import {
  type ChangesController,
  createChanges,
} from '@app/features/changes/primitives/create-changes';
import { createMockChangesContext } from '@app/features/changes/tests/mock-context';
import { ChangesSplit } from '@app/features/changes/views/ChangesSplit';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    /** The fixture's changes controller, for opening a file at a line. */
    changesPane?: ChangesController;
  }
}

/** The agent-session Changes pane over the large pull request's 500 files. */
function LargeChangesPane() {
  const { files, patch } = largeSampleChanges();
  const summary = gallerySummary();
  const context = createMockChangesContext({
    summary: summary.changeset
      ? {
          ...summary,
          changeset: {
            ...summary.changeset,
            files,
            additions: files.reduce((sum, file) => sum + file.additions, 0),
            deletions: files.reduce((sum, file) => sum + file.deletions, 0),
            patchBytes: patch.length,
          },
        }
      : summary,
    patch,
    sessionId: 'large-session',
  });
  const controller = createChanges({
    context,
    view: createLocalPaneViewState(),
    dismissed: createSignal<string>(),
  });
  window.changesPane = controller;
  return (
    <ChangesControllerProvider value={controller}>
      <div class="flex h-screen min-h-0 flex-col bg-panel">
        <ChangesSplit>
          <div class="flex-1 p-4 text-sm text-ink-muted">Session</div>
        </ChangesSplit>
      </div>
    </ChangesControllerProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <LargeChangesPane />, root);
