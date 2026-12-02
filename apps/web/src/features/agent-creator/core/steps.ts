/**
 * The creator's steps, in order. The character steps (face, role,
 * personality) go between `name` and `confirm` when they land; everything
 * that walks the steps reads this list.
 */
export const CREATOR_STEPS = ['name', 'confirm'] as const;

export type CreatorStep = (typeof CREATOR_STEPS)[number];

/** The step after `step`, or `undefined` on the last. */
export function nextStep(step: CreatorStep): CreatorStep | undefined {
  return CREATOR_STEPS[CREATOR_STEPS.indexOf(step) + 1];
}

/** The step before `step`, or `undefined` on the first. */
export function previousStep(step: CreatorStep): CreatorStep | undefined {
  const index = CREATOR_STEPS.indexOf(step);
  return index > 0 ? CREATOR_STEPS[index - 1] : undefined;
}

/** `step`'s place, counted from 1, for "Step 2 of 2". */
export function stepNumber(step: CreatorStep): number {
  return CREATOR_STEPS.indexOf(step) + 1;
}
