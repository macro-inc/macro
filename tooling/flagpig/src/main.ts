// flagPig: the local stack's feature-flag server.
//   PORT=8486 bun tooling/flagpig/src/main.ts
// Serves exactly the flags declared in feature-flags.json (FLAGPIG_DECLARED,
// default the repository root's), each at its declared `local` value unless
// overridden. Saved overrides live in the git-ignored file beside it
// (FLAGPIG_OVERRIDES, default `<declared>.local`), re-read when it changes.
// FLAGPIG_ON / FLAGPIG_OFF (comma-separated declared keys) set those flags on
// or off on every start, as unsaved overrides. Undeclared keys in either, or
// in the overrides file, are ignored with a warning (log, API, dashboard).

import { watchFile } from 'node:fs';
import { dirname, join } from 'node:path';
import { dashboardPage } from './dashboard';
import { DEFAULT_PATH, readDeclarations } from './declared';
import { readSdkExperimental } from '../../../packages/sdk/scripts/experimental-flags';
import { createHandler } from './server';
import { Store, startupFlags } from './store';

const port = Number(process.env.PORT ?? '8486');
if (!Number.isInteger(port) || port < 1 || port > 65535) {
  console.error(`flagpig: PORT must be a port number, got ${process.env.PORT}`);
  process.exit(1);
}
const declaredPath = process.env.FLAGPIG_DECLARED || DEFAULT_PATH;
const declared = readDeclarations(declaredPath);
const sdkSrcPath = process.env.FLAGPIG_SDK_SRC || join(dirname(declaredPath), 'packages/sdk/src');
const allSdkExperimental = readSdkExperimental(sdkSrcPath);
const sdkExperimental: Record<string, string[]> = {};
for (const [key, symbols] of Object.entries(allSdkExperimental)) {
  if (key in declared) {
    sdkExperimental[key] = symbols;
  } else {
    console.warn(
      `flagpig: SDK @experimental references undeclared flag ${key} (${symbols.join(', ')})`
    );
  }
}

const overridesPath = process.env.FLAGPIG_OVERRIDES || `${declaredPath}.local`;

let store: Store;
try {
  store = new Store(overridesPath, declared);
  store.start(startupFlags(process.env));
} catch (error) {
  console.error(`flagpig: ${(error as Error).message}`);
  process.exit(1);
}
let warned = store.warning();
if (warned) console.warn(`flagpig: ${warned}`);

// A stat poll, not an inotify watch: it sees the file appear, be replaced by
// a rename (an editor's or our own save) and disappear alike.
watchFile(overridesPath, { interval: 1000 }, () => {
  if (store.reload()) console.log(`flagpig: ${overridesPath} changed; serving its overrides`);
  const error = store.error();
  if (error) console.error(`flagpig: kept the last overrides: ${error}`);
  const warning = store.warning();
  if (warning && warning !== warned) console.warn(`flagpig: ${warning}`);
  warned = warning;
});

const dashboard = dashboardPage();

// Every interface, not just loopback: the stack's containers reach flagPig on
// `host.docker.internal`, Docker's host-gateway address, which differs by
// setup (docker0's address on Linux unless the daemon sets
// `host-gateway-ip`, a VM address under Docker Desktop, none when the
// default bridge is off) and isn't reliably discoverable from here. The API
// is unauthenticated, so this assumes a dev machine whose LAN or tailnet
// peers are trusted, as with the stack's other host ports.
const server = Bun.serve({
  port,
  hostname: '0.0.0.0',
  fetch: createHandler({ store, dashboard, sdkExperimental }),
});
console.log(
  `flagpig: listening on :${server.port}, ${Object.keys(declared).length} declared flags from ${declaredPath}, overrides in ${overridesPath}`
);
