import type { Ran, Shell } from '../behavior/context/shell.ts';

/** What a command printed and how it ended. */
export const ran = (code: number, stdout = '', stderr = ''): Ran => ({
  code,
  stdout,
  stderr,
});

export type FakeShell = Shell & {
  /** Every program run or started, in order. */
  readonly commands: (readonly string[])[];
};

/**
 * A shell that runs nothing: `answer` says what each command printed (a
 * success with no output if it returns nothing), and `commands` is what was
 * asked, so a test can say "it ran git, and nothing else".
 */
export const fakeShell = (
  answer: (argv: readonly string[]) => Ran | undefined = () => undefined
): FakeShell => {
  const commands: (readonly string[])[] = [];
  let pid = 1000;
  return {
    commands,
    run: async (argv) => {
      commands.push(argv);
      return answer(argv) ?? ran(0);
    },
    start: (argv) => {
      commands.push(argv);
      pid += 1;
      return {
        pid,
        exited: new Promise<number>(() => undefined),
        kill: () => undefined,
      };
    },
    alive: () => false,
  };
};
