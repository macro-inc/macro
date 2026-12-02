import { browserModule } from '../../capabilities/browser/index.ts';
import { captchaModule } from '../../capabilities/captcha/index.ts';
import type { Guard } from '../guard.ts';
import { broadcastStop } from './broadcast-stop.ts';
import { browserDevtools } from './browser.ts';
import { desktopSetup } from './desktop-setup.ts';
import { ghIdentityGuard } from './gh-identity.ts';
import { gitIdentityGuard } from './git-identity.ts';
import { noEmail } from './no-email.ts';
import { replyRunGuard } from './reply-run.ts';

/** Every guardrail on the agent's tool calls. Each is one file here, added to this list. */
export const guards: readonly Guard[] = [
  // First: while Macro staff have stopped the teammate, its reason is the one that counts.
  broadcastStop,
  ghIdentityGuard,
  gitIdentityGuard,
  noEmail,
  // The areas that drive the computer: never in a reply run.
  replyRunGuard({
    areas: ['browser', 'captcha'],
    functions: [browserModule, captchaModule].flatMap(({ functions }) =>
      Object.keys(functions)
    ),
  }),
  desktopSetup,
  // After reply-run, whose reason is the one a reply run needs.
  browserDevtools,
];
