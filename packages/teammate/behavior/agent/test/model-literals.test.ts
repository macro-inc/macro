import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';

const root = join(import.meta.dir, '../../..');
const modelId =
  /^(?:(?:anthropic|openai|google)\/)?(?:claude-|gpt-|gemini-)|^macro\/jev$/;

test('production model IDs come from the shipped role map', () => {
  const literals: string[] = [];
  const files = new Bun.Glob(
    '{index,cli,behavior/**/*,eval/**/*,skills/**/*}.ts'
  );
  for (const file of files.scanSync({ cwd: root })) {
    if (file.split('/').includes('test')) continue;
    const source = readFileSync(join(root, file), 'utf8');
    const scanner = ts.createScanner(
      ts.ScriptTarget.Latest,
      true,
      ts.LanguageVariant.Standard,
      source
    );
    for (
      let token = scanner.scan();
      token !== ts.SyntaxKind.EndOfFileToken;
      token = scanner.scan()
    ) {
      if (
        token !== ts.SyntaxKind.StringLiteral &&
        token !== ts.SyntaxKind.NoSubstitutionTemplateLiteral
      )
        continue;
      const literal = scanner.getTokenValue();
      if (modelId.test(literal)) literals.push(`${file}: ${literal}`);
    }
  }
  expect(literals).toEqual([]);
});
