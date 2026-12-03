import type { Step, Stepped } from '../behavior/capabilities/browser/browse.ts';
import type { BrowserContext } from '../behavior/capabilities/browser/context.ts';

export type FakeBrowser = Pick<BrowserContext['browser'], 'step'> & {
  /** Every step the agent took, in order. */
  readonly steps: Step[];
};

/** A page as a step returns it, with plain defaults. */
export const page = (over: Partial<Stepped> = {}): Stepped => ({
  url: 'https://example.com/',
  title: 'Example',
  ...over,
});

/**
 * The browser's step port with no browser: `answer` says what each step
 * shows (an empty example page if it returns nothing), and `steps` is what
 * the agent did.
 */
export const fakeBrowser = (
  answer: (step: Step) => Stepped | undefined = () => undefined
): FakeBrowser => {
  const steps: Step[] = [];
  return {
    steps,
    step: async (action) => {
      steps.push(action);
      return answer(action) ?? page();
    },
  };
};
