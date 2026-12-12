import { PROPERTY_OPTION_IDS } from '@property/constants';
import type { TaskStatus } from '@property/utils/task-status';
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import { PropertyValueIcon } from './PropertyValueIcon';

afterEach(cleanup);

const STATUS = PROPERTY_OPTION_IDS.STATUS;

function statusIconLabel(optionId: string, status?: TaskStatus) {
  const { container } = render(() => (
    <PropertyValueIcon optionId={optionId} status={status} />
  ));
  return container.querySelector('[role="img"]')?.getAttribute('aria-label');
}

it('shows the icon of each built-in Status', () => {
  const labels = Object.values(STATUS).map((id) => statusIconLabel(id));

  expect(labels.every(Boolean)).toBe(true);
  expect(new Set(labels).size).toBe(Object.values(STATUS).length);
});

it('shows the icon of the system Status a catalog copy comes from', () => {
  const copy = {
    id: 'copy-of-in-review',
    group: 'started',
    source_option_id: STATUS.IN_REVIEW,
  };

  expect(statusIconLabel(copy.id, copy)).toBe(
    statusIconLabel(STATUS.IN_REVIEW)
  );
});

it("shows a custom Status with its group's icon", () => {
  const custom = { id: 'custom-shipped', group: 'completed' };

  expect(statusIconLabel(custom.id, custom)).toBe(
    statusIconLabel(STATUS.COMPLETED)
  );
});

it('shows no Status icon for a Priority option', () => {
  expect(statusIconLabel(PROPERTY_OPTION_IDS.PRIORITY.HIGH)).toBeUndefined();
});
