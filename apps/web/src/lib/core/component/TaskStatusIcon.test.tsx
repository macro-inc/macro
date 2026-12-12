import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import type { TaskStatus } from '@property/utils/task-status';
import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it } from 'vitest';
import { TaskStatusIcon } from './TaskStatusIcon';

afterEach(cleanup);

const STATUS = PROPERTY_OPTION_IDS.STATUS;

function iconName(status: TaskStatus) {
  const { container } = render(() => <TaskStatusIcon status={status} />);
  return container
    .querySelector('[data-macro-icon]')
    ?.getAttribute('data-macro-icon');
}

it('gives Duplicate its own icon, apart from Canceled', () => {
  expect(iconName(STATUS.DUPLICATE)).toBe('task-duplicate-fill');
  expect(iconName(STATUS.CANCELED)).toBe('task-canceled-fill');
});

it('gives a catalog copy of Duplicate the Duplicate icon', () => {
  const copy = {
    id: 'copy-of-duplicate',
    group: 'canceled',
    source_option_id: STATUS.DUPLICATE,
  };

  expect(iconName(copy)).toBe('task-duplicate-fill');
});
