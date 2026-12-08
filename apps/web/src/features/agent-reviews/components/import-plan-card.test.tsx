/** @vitest-environment jsdom */
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import type { ImportProgress } from '../core/import-plan';
import { ImportPlanCard } from './import-plan-card';

afterEach(cleanup);

const NONE = () => false;
const NOTHING = () => {};

/** A failed Attio write whose report samples 50 of its failed records. */
function failedAttioWrite(failureCount: number | undefined): ImportProgress {
  return {
    reviewId: 'review',
    status: 'failed',
    errorKind: null,
    error: null,
    scanned: null,
    onTeam: true,
    counts: {
      pages: 0,
      databases: 0,
      copy: 0,
      tasks: 0,
      skip: 0,
      hand: 0,
      deciding: 0,
    },
    imported: 0,
    waiting: 0,
    writing: 0,
    failures: Array.from({ length: 50 }, (_, index) => ({
      id: `company-${index}`,
      title: `Company ${index}`,
      reason: 'It could not be written.',
    })),
    failureCount,
    crm: null,
    drive: null,
  };
}

function renderCard(progress: ImportProgress) {
  render(() => (
    <ImportPlanCard
      source="attio"
      title="Attio CRM import"
      summary=""
      sharingSummary=""
      totals={[]}
      planningStatus=""
      alreadyInMacroSummary=""
      alreadyInMacro={[]}
      entityHref={() => undefined}
      onOpenEntity={NOTHING}
      phase={{ kind: 'failed', errorKind: null }}
      progress={progress}
      nodes={[]}
      hasPlan
      isCollapsed={NONE}
      isShowingRows={NONE}
      isExcluded={NONE}
      isShared={NONE}
      canAct={false}
      editable={false}
      dismissable={false}
      startedByAgent={false}
      working={false}
      stopping={false}
      count={0}
      volume={{
        projects: 0,
        pipelines: 0,
        companies: 0,
        contacts: 0,
        deals: 0,
        documents: 0,
        databases: 0,
        rows: 0,
        taskLists: 0,
        tasks: 0,
        folders: 0,
        files: 0,
      }}
      onToggleExpanded={NOTHING}
      onToggleRows={NOTHING}
      onIncludedChange={NOTHING}
      onSharedChange={NOTHING}
      onApprove={NOTHING}
      onDismiss={NOTHING}
      onStop={NOTHING}
    />
  ));
}

it("heads a CRM write's failures with the report's total, not its 50-row sample", () => {
  renderCard(failedAttioWrite(51));

  const failures = screen.getByRole('region', { name: 'Failures' });
  expect(failures.querySelector('h4')?.textContent).toBe(
    "51 objects couldn't be imported"
  );
  expect(failures.querySelectorAll('li')).toHaveLength(50);
});

it('falls back to the sample when the report has no total', () => {
  renderCard(failedAttioWrite(undefined));

  const failures = screen.getByRole('region', { name: 'Failures' });
  expect(failures.querySelector('h4')?.textContent).toBe(
    "50 objects couldn't be imported"
  );
});
