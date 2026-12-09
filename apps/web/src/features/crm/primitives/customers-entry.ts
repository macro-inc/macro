import type { Accessor } from 'solid-js';

/**
 * Whether navigation offers Customers. Entry points keep it until CRM access
 * is proven denied; after that a member keeps it while a pipeline is shared
 * with them, the one part of Customers they can still open. The pipeline list
 * is asked for only while access is denied.
 */
export function createCustomersEntry(input: {
  allowed: Accessor<boolean>;
  teamId: Accessor<string | undefined>;
  hasPipelines(teamId: Accessor<string | undefined>): Accessor<boolean>;
}): Accessor<boolean> {
  const hasPipelines = input.hasPipelines(() =>
    input.allowed() ? undefined : input.teamId()
  );
  return () => input.allowed() || hasPipelines();
}
