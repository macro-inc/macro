import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  COMPANY_SECTIONS,
  CONTACT_SECTIONS,
  type CrmRecordSection,
} from '../core/record';
import { RecordTabs } from './record-tabs';

const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));

beforeEach(() => {
  // The phone section drawer measures itself; jsdom has no ResizeObserver.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  cleanup();
  device.touch = false;
  vi.unstubAllGlobals();
});

const records = [
  {
    record: 'company',
    sections: COMPANY_SECTIONS,
    labels: [
      'Overview',
      'Team',
      'Emails',
      'Files',
      'Tasks',
      'Projects',
      'Calls',
    ],
  },
  {
    record: 'contact',
    sections: CONTACT_SECTIONS,
    labels: ['Overview', 'Emails', 'Files', 'Tasks', 'Projects', 'Calls'],
  },
];

function renderTabs(sections: readonly CrmRecordSection[]) {
  const [section, setSection] = createSignal<CrmRecordSection>('overview');
  render(() => (
    <>
      <RecordTabs sections={sections} value={section()} onChange={setSection} />
      <p>Showing {section()}</p>
    </>
  ));
}

it.each(records)(
  'opens a $record’s Projects tab, listed right after Tasks',
  ({ sections, labels }) => {
    renderTabs(sections);
    expect(
      screen
        .getAllByRole<HTMLInputElement>('radio')
        .map((tab) => tab.labels?.[0]?.textContent)
    ).toEqual(labels);
    fireEvent.click(screen.getByText('Projects', { exact: true }));
    expect(screen.getByText('Showing projects')).toBeTruthy();
  }
);

it.each(records)(
  'opens a $record’s Projects from the phone’s section drawer, after Tasks',
  async ({ sections, labels }) => {
    device.touch = true;
    renderTabs(sections);
    fireEvent.click(screen.getByRole('button', { name: 'View: Overview' }));
    const options = await screen.findAllByRole('radio');
    expect(options.map((option) => option.getAttribute('aria-label'))).toEqual(
      labels
    );
    fireEvent.click(screen.getByRole('radio', { name: 'Projects' }));
    expect(screen.getByText('Showing projects')).toBeTruthy();
  }
);
