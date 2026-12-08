import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { DiffStyle, PaneLayout } from '../core/layout';
import { createMockChangesContext, mockChangeset } from '../tests/mock-context';
import { createChanges } from './create-changes';

function setup() {
  const context = createMockChangesContext({
    summary: { changeset: mockChangeset(), capturing: false },
  });
  const [layout, setLayout] = createSignal<PaneLayout>('closed');
  const [diffStyle, setDiffStyle] = createSignal<DiffStyle>('unified');
  const [dismissed, setDismissed] = createSignal<string>();
  const changes = createChanges({
    context,
    view: { layout, setLayout, diffStyle, setDiffStyle },
    dismissed: [dismissed, setDismissed],
  });
  return { context, changes };
}

describe('changes-ready handoff', () => {
  it('stays offered while the pull request is open or its state is unknown', () => {
    createRoot((dispose) => {
      const { context, changes } = setup();
      expect(changes.handoffVisible()).toBe(true);
      context.setPullRequestState('open');
      expect(changes.handoffVisible()).toBe(true);
      dispose();
    });
  });

  it('is withdrawn once the pull request is merged or closed, and returns on reopen', () => {
    createRoot((dispose) => {
      const { context, changes } = setup();
      context.setPullRequestState('merged');
      expect(changes.handoffVisible()).toBe(false);
      context.setPullRequestState('closed');
      expect(changes.handoffVisible()).toBe(false);
      context.setPullRequestState('open');
      expect(changes.handoffVisible()).toBe(true);
      dispose();
    });
  });

  it('is withdrawn when dismissed, while the pane is open, or without files', () => {
    createRoot((dispose) => {
      const { context, changes } = setup();
      changes.layout.open();
      expect(changes.handoffVisible()).toBe(false);
      changes.layout.close();
      expect(changes.handoffVisible()).toBe(true);
      changes.dismissHandoff();
      expect(changes.handoffVisible()).toBe(false);
      context.setSummary({
        changeset: mockChangeset({ id: 'cs-2', files: [] }),
        capturing: false,
      });
      expect(changes.handoffVisible()).toBe(false);
      dispose();
    });
  });
});
