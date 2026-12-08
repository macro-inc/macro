import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createSidebarSectionOpen } from './create-sidebar-section-open';

const user = vi.hoisted(() => ({ id: 'macro|one@example.com' }));
vi.mock('@core/context/user', () => ({ useUserId: () => () => user.id }));

function mount(sectionId: string) {
  return createRoot((dispose) => ({
    section: createSidebarSectionOpen({ key: 'calendar-sidebar', sectionId }),
    dispose,
  }));
}

afterEach(() => {
  localStorage.clear();
  user.id = 'macro|one@example.com';
});

describe('calendar sidebar sections', () => {
  it('stay folded after a reload, per section and per account', async () => {
    const first = mount('upcoming-events');
    expect(first.section.open()).toBe(true);
    first.section.setOpen(false);
    await Promise.resolve();
    first.dispose();

    const reloaded = mount('upcoming-events');
    expect(reloaded.section.open()).toBe(false);
    expect(mount('calendars').section.open()).toBe(true);

    user.id = 'macro|two@example.com';
    expect(mount('upcoming-events').section.open()).toBe(true);
  });

  it('opens again once reopened', async () => {
    const first = mount('booking-links');
    first.section.setOpen(false);
    await Promise.resolve();
    first.section.setOpen(true);
    await Promise.resolve();
    first.dispose();

    expect(mount('booking-links').section.open()).toBe(true);
  });
});
