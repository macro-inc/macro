import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import ts from 'typescript';

const root = join(import.meta.dir, '../../..');
const modelId =
  /^(?:anthropic|openai|google|macro)\/[\w./-]+$|^(?:claude-(?:opus|sonnet|haiku|\d)|gpt-|gemini-)/;

test('production model IDs come from the shipped role map', () => {
  const literals: string[] = [];
  const typescriptFiles = new Bun.Glob('**/*.ts');
  const files = [
    'index.ts',
    'cli.ts',
    'commands.ts',
    ...['behavior', 'eval', 'skills'].flatMap((directory) =>
      Array.from(
        typescriptFiles.scanSync({ cwd: join(root, directory) }),
        (file) => join(directory, file)
      )
    ),
  ];
  for (const file of files) {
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
