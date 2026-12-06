/**
 * The creator's steps, in order; everything that walks the steps reads this
 * list. The character steps (face, role, personality) are work in progress
 * until the native creator replaces them.
 */
export const CREATOR_STEPS = [
  'name',
  'face',
  'role',
  'personality',
  'confirm',
] as const;

export type CreatorStep = (typeof CREATOR_STEPS)[number];

/** Steps shown as work in progress. */
export type WorkInProgressStep = Extract<
  CreatorStep,
  'face' | 'role' | 'personality'
>;

/** The step after `step`, or `undefined` on the last. */
export function nextStep(step: CreatorStep): CreatorStep | undefined {
  return CREATOR_STEPS[CREATOR_STEPS.indexOf(step) + 1];
}

/** The step before `step`, or `undefined` on the first. */
export function previousStep(step: CreatorStep): CreatorStep | undefined {
  const index = CREATOR_STEPS.indexOf(step);
  return index > 0 ? CREATOR_STEPS[index - 1] : undefined;
}

/** `step`'s place, counted from 1, for "Step 2 of 5". */
export function stepNumber(step: CreatorStep): number {
  return CREATOR_STEPS.indexOf(step) + 1;
}
