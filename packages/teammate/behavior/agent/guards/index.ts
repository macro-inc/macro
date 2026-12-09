import { browserModule } from '../../capabilities/browser/index.ts';
import { captchaModule } from '../../capabilities/captcha/index.ts';
import type { Guard } from '../guard.ts';
import { browserDevtools } from './browser.ts';
import { desktopSetup } from './desktop-setup.ts';
import { ghIdentityGuard } from './gh-identity.ts';
import { gitIdentityGuard } from './git-identity.ts';
import { libraryStateGuard } from './library-state.ts';
import { mailWakeGuard } from './mail-wake.ts';
import { noEmail } from './no-email.ts';
import { replyRunGuard } from './reply-run.ts';

/** Every guardrail on the agent's tool calls. Each is one file here, added to this list. */
export const guards: readonly Guard[] = [
  ghIdentityGuard,
  gitIdentityGuard,
  libraryStateGuard,
  noEmail,
  // A run woken by mail: held to less than any other.
  mailWakeGuard,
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
