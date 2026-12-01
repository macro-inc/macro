/**
 * Changes how the teammate works: its guiding principles, its persona, or
 * (only to record what its owner said, naming their message) its standing
 * instructions. The skill only proposes; the self area's gates decide
 * (layer only, trailers, rate limits, shape, the base-conflict check, the
 * core evals) and land it, and the change then shows in Activity, where the
 * owner can revert it. A refused change is blocked with the gate's reason.
 */
import { z } from 'zod';
import { blocked, stop } from '../../behavior/capabilities/skills/outcome.ts';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import guidance from './guidance.md' with { type: 'text' };

export const developCharacter = skill({
  name: 'develop-character',
  version: 1,
  useWhen:
    'Use when experience or your owner shows you should work differently: change your guiding principles, your persona (voice, style), or record in AGENT.md what your owner said.',
  input: z.object({
    /** One sentence your owner will read in Activity. */
    why: z.string().min(1),
    /** The run that led here: `wake <id>` or `reflection <id>`. */
    cause: z.string().regex(/^(wake|reflection) \S+$/),
    /** The whole new PRINCIPLES.md. */
    principles: z.string().min(1).optional(),
    /** The whole new config/persona.json. */
    persona: z
      .object({
        jobDescription: z.string(),
        personality: z.string(),
        voice: z.string().optional(),
        style: z.string().optional(),
      })
      .optional(),
    /** The whole new AGENT.md, only to record what your owner said, with their message's id. */
    standing: z
      .object({ text: z.string().min(1), ownerSaid: z.string().min(1) })
      .optional(),
  }),
  output: z.object({ sha: z.string() }),
  needs: { self: ['propose'] },
  guidance,
  run: async (s, change) => {
    const developed = await s.self.develop(change);
    if (developed.kind === 'refused')
      throw stop(blocked(`a gate refused it: ${developed.reason}`));
    return { sha: developed.sha };
  },
});
