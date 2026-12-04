/**
 * A page's write to one of the viewer's own connected apps, made with the
 * person's own session after they confirmed it in Macro. The page's
 * credential can never make it: the harness refuses a page's write.
 */

import { throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import type { AppWrite } from '../bridge/bridge';

/** Make `write` as the person; answers the tool's result. */
export async function writeOwnAppAsPerson(write: AppWrite) {
  return await throwOnErr(() =>
    agentHarnessServiceClient.callOwnAppTool(write.app, {
      tool: write.tool,
      arguments: write.arguments,
    })
  );
}
