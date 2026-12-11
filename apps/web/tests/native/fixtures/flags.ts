/**
 * Flags the native suite changes from the browser suites' defaults
 * (`suiteFlags` in tests/flagpig-fake.ts). The fixture serves no sync stream,
 * so the app pages as production does with streamed sync off; the
 * over-the-air update UI stays hidden.
 */
export const NATIVE_FLAGS = {
  'enable-streamed-cache-sync': false,
  'disable-auto-update-ui': true,
};
