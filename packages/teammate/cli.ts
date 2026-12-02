/**
 * bin/agent: the agent from the command line.
 *
 *   bin/agent run | list | describe | exec | guard | <function>   as the agent (`commands.ts`)
 *   bin/agent eval [flags]                                       the brain evaluation (`eval/cli.ts`)
 *
 * The agent's commands load its whole context from its environment, and exit
 * 78 without it. `eval` builds its own fixture world and connects to models
 * through the relay or enrollment credentials, independently of the runtime.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';

const [command, ...rest] = process.argv.slice(2);

if (command === 'eval') {
  const { evaluate } = await import('./eval/cli.ts');
  await evaluate(rest);
} else await import('./commands.ts');
