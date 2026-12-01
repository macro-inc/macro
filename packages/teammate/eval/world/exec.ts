/**
 * A script's own process in the eval, as `cli.ts exec` is the agent's:
 * `bun exec.ts <run directory> <browser endpoint> <bridge url> <bridge token>`, the script on stdin, its
 * result on the marked line `inSubprocess` reads.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';
import { join } from 'node:path';
import { execute, resultLine } from '@macro-inc/muppet/core/code';
import { load, worldContext } from './index.ts';
import { openWorld } from './state.ts';

const [runDirectory, endpoint, url, token] = process.argv.slice(2);
if (
  runDirectory === undefined ||
  endpoint === undefined ||
  url === undefined ||
  token === undefined
) {
  console.error(
    'usage: bun exec.ts <run directory> <browser endpoint> <bridge url> <bridge token>'
  );
  process.exit(2);
}
const world = openWorld(join(runDirectory, 'world'));
const executed = await execute(
  worldContext(world, { runDirectory, endpoint, bridge: { url, token } }),
  load
)(await Bun.stdin.text());
process.stdout.write(resultLine(executed));
process.exit(0);
