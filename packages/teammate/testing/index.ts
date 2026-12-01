/**
 * What a test of the agent's own code needs, in one import: a context in
 * memory and the fakes behind it. See TESTING.md.
 */
export { day, type FixedClock, fixedClock } from './clock.ts';
export {
  type FakeContext,
  fakeContext,
  join,
  root,
  settings,
} from './context.ts';
export { type MemoryDisk, memoryDisk } from './disk.ts';
export { type FakeShell, fakeShell, ran } from './shell.ts';
