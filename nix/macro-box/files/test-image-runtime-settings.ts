/**
 * The image's pinned runtime reads a new teammate's settings: `agent.json`
 * as the harness renders it from this tree's starter template, as the brain
 * migration that moves the model out of it leaves it, and with a key a
 * newer harness added. It loads them as the runtime's start does
 * (`behavior/context/index.ts` `base`): `agent.json` through
 * `parseSettings`, `config/models.json` through `roles`.
 *
 * usage: bun test-image-runtime-settings.ts <runtime's @macro-inc/teammate> <starter template>
 */
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [teammate, starter] = process.argv.slice(2);
if (teammate === undefined || starter === undefined) {
  console.error('usage: test-image-runtime-settings.ts <teammate> <starter>');
  process.exit(2);
}

const { parseSettings } = await import(
  join(teammate, 'behavior/context/settings.ts')
);
// Runtimes before the model roles had no `config/models.json`.
const rolesModule = join(teammate, 'behavior/agent/roles.ts');
const modelRoles = (await Bun.file(rolesModule).exists())
  ? await import(rolesModule)
  : undefined;

/** `agent.json` as `crates/agents/agent_git`'s `WorkspaceTemplate::render` writes it. */
const seeded: Record<string, unknown> = {
  ...JSON.parse(readFileSync(join(starter, 'agent.example.json'), 'utf8')),
  owner: 'macro|owner@example.com',
  me: 'macro|agent@example.com',
  name: 'Fox',
  email: 'agent@example.com',
  timeZone: 'UTC',
};
const { model: _model, thinking: _thinking, ...migrated } = seeded;

const cases: readonly {
  readonly name: string;
  readonly settings: Record<string, unknown>;
  readonly unknownKeys: readonly string[];
}[] = [
  { name: 'freshly seeded', settings: seeded, unknownKeys: [] },
  { name: 'migrated: no model', settings: migrated, unknownKeys: [] },
  {
    name: 'seeded by a newer harness',
    settings: { ...migrated, aKeyFromANewerHarness: true },
    unknownKeys: ['aKeyFromANewerHarness'],
  },
];

let failed = false;
for (const { name, settings, unknownKeys } of cases) {
  const workspace = mkdtempSync(join(tmpdir(), 'workspace-'));
  const file = join(workspace, 'agent.json');
  writeFileSync(file, JSON.stringify(settings, null, 2));
  try {
    const parsed = parseSettings(readFileSync(file, 'utf8'), file, () => {});
    modelRoles?.roles(
      undefined,
      join(workspace, ...modelRoles.rolesOverrideFile)
    );
    const found = JSON.stringify([...parsed.unknownKeys].sort());
    const expected = JSON.stringify([...unknownKeys].sort());
    if (found !== expected) throw new Error(`unknown keys ${found}, not ${expected}`);
    console.log(`ok   ${name}`);
  } catch (error) {
    console.log(`FAIL ${name}: ${error instanceof Error ? error.message : error}`);
    failed = true;
  }
}
process.exit(failed ? 1 : 0);
