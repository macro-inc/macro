/**
 * The agent's own capabilities as a library it reuses: each one it wrote
 * (`capabilities/<name>/`), its functions, the tests beside it, and how the
 * latest check `land` ran on its brain came out. A capability with no test
 * beside it is flagged untested: `land` refuses any change to it until it
 * has one.
 */
import type { TestLine } from '../jobs/tests.ts';

/** One of the agent's own capabilities, as its repository has it. */
export type OwnCapability = {
  readonly name: string;
  readonly summary: string;
  /** Its functions, by name. */
  readonly functions: readonly string[];
  /** Its test files (`capabilities/<name>/test/*.test.ts`), by name. */
  readonly tests: readonly string[];
};

export type LibraryPorts = {
  /** Every capability the agent wrote, with the tests beside it. */
  readonly own: () => Promise<readonly OwnCapability[]>;
  /** The latest check land ran on the agent's brain, if any. */
  readonly lastCheck: () => Promise<TestLine | undefined>;
};

/** One capability in the library, and whether it is tested. */
export type LibraryEntry = OwnCapability & { readonly tested: boolean };

/** What `myCapabilities` returns. */
export type MyCapabilities = {
  readonly capabilities: readonly LibraryEntry[];
  /** The names of those with no test beside them. */
  readonly untested: readonly string[];
  /** How the latest check land ran on your brain came out. */
  readonly lastCheck?: TestLine;
  /** How to grow the library. */
  readonly howTo: string;
};

export const howTo =
  'Call one of these before writing new code for the same job. A script that worked twice becomes a function in a capability of your own, with a test beside it (`capabilities/<name>/test/<behavior>.test.ts`); the write-brain-tests skill has the model. An untested capability gets a test before anything else changes in it: land refuses the change otherwise.';

/** The library: every own capability with its tests, and the latest check. */
export const library = async (ports: LibraryPorts): Promise<MyCapabilities> => {
  const [own, lastCheck] = await Promise.all([ports.own(), ports.lastCheck()]);
  const capabilities = own.map((capability) => ({
    ...capability,
    tested: capability.tests.length > 0,
  }));
  return {
    capabilities,
    untested: capabilities
      .filter(({ tested }) => !tested)
      .map(({ name }) => name),
    ...(lastCheck === undefined ? {} : { lastCheck }),
    howTo,
  };
};
