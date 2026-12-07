/** A routine row's context menu in the routine list, and its runs' start. */
export default {
  runNow: 'Run now',
  turnOn: 'Turn on',
  turnOff: 'Turn off',
  runStarted: 'Run started',
  runFailed: 'Failed to start run',
  // Why a run didn't start; {{apps}} is the routine's apps, as a list.
  appsNotConnected: {
    one: "This routine needs {{apps}} connected. Connect it under Connections on the routine's page, then run it again.",
    other:
      "This routine needs {{apps}} connected. Under Connections on the routine's page, connect any that aren't, then run it again.",
  },
  appsUnsupported: {
    one: "The agent this routine runs on can't use apps. Remove {{apps}} from the routine or pick another agent, then run it again.",
    other:
      "The agent this routine runs on can't use apps. Remove {{apps}} from the routine or pick another agent, then run it again.",
  },
  duplicated: 'Duplicated',
  duplicateFailed: 'Failed to duplicate routine',
  keepFailed: 'Failed to keep the routine',
};
