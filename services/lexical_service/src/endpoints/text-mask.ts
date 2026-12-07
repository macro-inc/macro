import { OpenAPIRoute } from 'chanfana';
import type { Context } from 'hono';
import { z } from 'zod';
import { handleEndpointError } from '../lib/error-handler';
import { standardErrorResponses } from '../lib/schemas';
import { mask, unmask } from '../lib/text-mask';

const format = z
  .enum(['markdown', 'email-markdown', 'email-html'])
  .describe(
    '`markdown`: Macro Markdown. `email-markdown`: Macro-authored or plain-text email, which also keys `>` quotes and the `--` signature. `email-html`: a sanitized email body.'
  );
const maxPartChars = z
  .number()
  .int()
  .positive()
  .describe('Part size budget; a bigger top-level block goes alone.');

const maskRequest = z.object({ format, content: z.string(), maxPartChars });
const maskResponse = z.object({ parts: z.array(z.string()) });
const unmaskRequest = z.object({
  format,
  content: z
    .string()
    .describe('The original content, masked again to rebuild its keys.'),
  parts: z.array(z.string()).describe('The model output, one per masked part.'),
  maxPartChars: maxPartChars.describe(
    'The budget the content was masked with.'
  ),
});
const unmaskResponse = z.union([
  z.object({ content: z.string() }),
  z.object({ failedParts: z.array(z.number().int()) }),
]);

const json = <T extends z.ZodType>(schema: T) => ({
  content: { 'application/json': { schema } },
});

export class TextMaskEndpoint extends OpenAPIRoute {
  schema = {
    summary: 'Mask what a model must not change',
    description:
      'Splits content into parts with everything a model must not change replaced by `<ZQxxxx/>` content-hash keys: Markdown mentions, embeds, code, images, autolinks, email addresses and link destinations (`[label](<ZQxxxx/>)`); email HTML signatures, quoted history, hidden content, bare URLs and email addresses, with each element\'s attributes replaced by `k="<hash>"`. Stateless: unmask masks again to rebuild the keys.',
    request: { body: json(maskRequest) },
    responses: {
      200: { description: 'The masked parts', ...json(maskResponse) },
      ...standardErrorResponses,
    },
  };

  async handle(c: Context) {
    try {
      const { body } = await this.getValidatedData<typeof this.schema>();
      return c.json({
        parts: mask(body.format, body.content, body.maxPartChars),
      });
    } catch (error) {
      return handleEndpointError(error, c);
    }
  }
}

export class TextUnmaskEndpoint extends OpenAPIRoute {
  schema = {
    summary: 'Check model output and restore what was masked',
    description:
      'Checks each part against what was sent, allowing only text to change (email: the same tags, `k` attributes and keys in order; Markdown: every key once, the same block kinds in order, no new links, images or mentions), then restores keys and attributes. Returns the restored content, or the indexes of the parts that failed.',
    request: { body: json(unmaskRequest) },
    responses: {
      200: {
        description: 'The restored content or the failed parts',
        ...json(unmaskResponse),
      },
      ...standardErrorResponses,
    },
  };

  async handle(c: Context) {
    try {
      const { body } = await this.getValidatedData<typeof this.schema>();
      return c.json(
        unmask(body.format, body.content, body.parts, body.maxPartChars)
      );
    } catch (error) {
      return handleEndpointError(error, c);
    }
  }
}
