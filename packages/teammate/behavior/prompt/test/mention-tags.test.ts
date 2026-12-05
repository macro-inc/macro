// The charter's "Mentioning Macro items" is Macro's own agent's mention
// rules word for word: one text, kept in crates/ai/sessions/agent_prompts, copied here because
// the runtime ships this package alone.
import { expect, test } from 'bun:test';
import { join } from 'node:path';

const repository = join(import.meta.dir, '..', '..', '..', '..', '..');

test("the mention rules are Macro's own agent's, word for word", async () => {
  const ours = await Bun.file(
    join(import.meta.dir, '..', 'charter', 'mention-tags.md')
  ).text();
  const macros = await Bun.file(
    join(
      repository,
      'crates',
      'agents',
      'agent_prompts',
      'src',
      'mention_tags.md'
    )
  ).text();
  expect(ours).toBe(macros);
});
