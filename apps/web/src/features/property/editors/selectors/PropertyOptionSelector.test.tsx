import { PROPERTY_OPTION_IDS } from '@property/constants';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { PropertyOptionSelector } from './PropertyOptionSelector';
import type { SelectableOption } from './types';

// The search input focuses itself once visible; jsdom has no observer.
beforeEach(() => {
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      observe() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const STATUS_OPTIONS: SelectableOption[] = [
  {
    id: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
    label: 'Not started',
  },
  {
    id: 'copy-of-in-progress',
    label: 'In progress',
    status: {
      id: 'copy-of-in-progress',
      group: 'started',
      source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
    },
  },
  {
    id: 'custom-shipped',
    label: 'Shipped',
    status: { id: 'custom-shipped', group: 'completed' },
  },
];

function renderStatusMenu() {
  return render(() => (
    <PropertyOptionSelector
      config={{ isMultiSelect: false, placeholder: 'Change status' }}
      options={STATUS_OPTIONS}
      isLoading={false}
      error={null}
      selectedOptions={() => new Set()}
      onToggleOption={vi.fn()}
    />
  ));
}

it('shows a Status icon on every status option', () => {
  renderStatusMenu();

  for (const option of STATUS_OPTIONS) {
    const row = screen.getByText(option.label).closest('.group');
    expect(row?.querySelector('[role="img"]'), option.label).not.toBeNull();
  }
});
