/** The desktop app's bundled local runtime (macrod) and its notices. */
export default {
  title: 'Run agents on this computer',
  description:
    'Macro runs the coding agents you already have, like Claude Code and Codex, right here with your own subscriptions and files.',
  scanning: 'Looking for agents on this computer…',
  found: 'Found {{agent}} on this computer.',
  noAgents:
    'No supported agents were found. Install Claude Code, Codex, OpenCode, or OpenClaw, then scan again.',
  scanAgain: 'Scan again',
  setUp: 'Set up',
  setUpWith: 'Set up {{agent}}',
  options: 'Options',
  agentLabel: 'Agent',
  workspaceLabel: 'Workspace folder',
  workspaceHint: "Where sessions run. Created if it doesn't exist.",
  fullAccess: 'Full access',
  suggested: 'Suggested',
  fullAccessHint:
    'Let agents run commands and edit files without asking each time.',
  connectorHint: 'A small connector is downloaded on first start.',
  stepDetect: 'Find an agent',
  stepDetectDone: 'Found {{agent}}',
  stepConnect: 'Connect this computer',
  stepConnectStarting: 'Starting Macro on this computer…',
  stepConnectInstalling: 'Installing the {{agent}} connector…',
  stepConnectPairing: 'Linking this computer to your account…',
  stepAgent: 'Create your agent',
  stepAgentDone: '@{{handle}} is ready',
  otherAccount:
    'This computer is connected to another Macro account. Sign in with that account to run agents here.',
  tryAgain: 'Try again',
  readyTitle: '@{{handle}} is ready',
  readyDescription:
    'Mention it in any channel or start a session. It runs on this computer while Macro is open.',
  readyWorkspace: 'Sessions run in {{workspace}}.',
  startSession: 'Start a session',
  done: 'Done',
  close: 'Close',
  later: 'Not now',
  connectedTitle: 'This computer is connected',
  connectedDescription: 'Close to run this agent on it.',
  thisComputer: 'This computer',
  thisComputerChecking: 'Checking this computer',
  thisComputerDescription:
    'The desktop app includes macrod, so there is nothing to download and no pairing code to enter. Set up finds your agent, starts macrod, and connects this computer to your account.',
  connectOtherMachine: 'Connect a different machine',
  setUpThisComputer: 'Set up this computer instead',
  promptTitle: 'Run agents on this computer',
  promptBody:
    'Use Claude Code, Codex, and other agents you have installed from Macro, in one click.',
  staleCredential:
    'This agent’s access to Macro is out of date. Your next message restarts it with fresh access once it is idle.',
  staleCredentialHint:
    'Its Macro tools are refused until it restarts. While it is still busy, your message reaches it as it is.',
};
