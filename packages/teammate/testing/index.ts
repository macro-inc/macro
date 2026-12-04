/**
 * What a test of the agent's own code needs, in one import: a context in
 * memory and the fakes behind it. See TESTING.md. The scenario runner is
 * `testing/scenario.ts`, imported on its own because it loads the eval world.
 */
export { type FakeBrowser, fakeBrowser, page } from './browser.ts';
export { type FakeChat, fakeChat, type Said } from './chat.ts';
export { day, type FixedClock, fixedClock } from './clock.ts';
export {
  type FakeContext,
  fakeContext,
  join,
  root,
  settings,
} from './context.ts';
export { type MemoryDisk, memoryDisk } from './disk.ts';
export { type FakeMailbox, fakeMailbox } from './mailbox.ts';
export { type FakeShell, fakeShell, ran } from './shell.ts';
