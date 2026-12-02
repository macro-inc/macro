import { describe, expect, it } from 'vitest';
import {
  askForSlot,
  leaveSlot,
  NO_PREVIEW_SLOTS,
  type PreviewSlots,
} from './preview-slots';

const LIMIT = 2;

function ask(slots: PreviewSlots, ...ids: number[]) {
  return ids.reduce((current, id) => askForSlot(current, id, LIMIT), slots);
}

describe('preview slots', () => {
  it('runs cards up to the limit and lines up the rest in order', () => {
    expect(ask(NO_PREVIEW_SLOTS, 1, 2, 3, 4)).toEqual({
      live: [1, 2],
      waiting: [3, 4],
    });
  });

  it('asks once however often a card asks', () => {
    const slots = ask(NO_PREVIEW_SLOTS, 1, 2, 3);
    expect(ask(slots, 1, 3)).toBe(slots);
  });

  it('gives a freed slot to the first card waiting', () => {
    const slots = ask(NO_PREVIEW_SLOTS, 1, 2, 3, 4);
    expect(leaveSlot(slots, 1, LIMIT)).toEqual({ live: [2, 3], waiting: [4] });
  });

  it('drops a card that leaves the line without taking a slot', () => {
    const slots = ask(NO_PREVIEW_SLOTS, 1, 2, 3, 4);
    expect(leaveSlot(slots, 3, LIMIT)).toEqual({ live: [1, 2], waiting: [4] });
    expect(leaveSlot(slots, 9, LIMIT)).toBe(slots);
  });
});
