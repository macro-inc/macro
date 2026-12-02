import { readdirSync, readFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import type { Node } from 'typescript/ast';
import { SyntaxKind } from 'typescript/ast';
import {
  isCallExpression,
  isExportDeclaration,
  isImportDeclaration,
  isStringLiteral,
} from 'typescript/ast/is';
import { API } from 'typescript/sync';
import { expect, it } from 'vitest';

const src = resolve(import.meta.dirname, '../src');

it('type-checks production core without DOM libraries', () => {
  const configPath = resolve(src, '../tsconfig.core.json');
  const api = new API({ cwd: dirname(configPath) });
  try {
    // Parsing alone accepts a truncated config; reading it reports that.
    const read = api.readConfigFile(configPath);
    expect(read.error?.text).toBeUndefined();
    const parsed = api.parseJsonConfigFileContent(read.config, {
      configFileName: configPath,
    });
    const program = api.createProgram(parsed.fileNames, parsed.options);
    const found = [
      ...parsed.errors,
      ...program.getProgramDiagnostics(),
      ...program.getGlobalDiagnostics(),
      ...program.getSyntacticDiagnostics(),
      ...program.getSemanticDiagnostics(),
    ];
    expect(found.map(({ text }) => text)).toEqual([]);
  } finally {
    api.close();
  }
});
function files(path: string): string[] {
  return readdirSync(path, { withFileTypes: true }).flatMap((entry) => {
    const file = resolve(path, entry.name);
    return entry.isDirectory()
      ? files(file)
      : file.endsWith('.ts') && !file.endsWith('.test.ts')
        ? [file]
        : [];
  });
}

it('enforces core -> parsers and browser -> core, with no framework or app imports', () => {
  const violations: string[] = [];
  const api = new API();
  try {
    for (const file of files(src)) {
      const retained = api.createSourceFile(file, readFileSync(file, 'utf8'));
      try {
        const source = retained.sourceFile;
        function check(name: string) {
          const target = relative(src, resolve(dirname(file), name));
          if (name === 'parse5' || name === 'css-tree') return;
          if (
            !name.startsWith('.') ||
            target.startsWith('..') ||
            (relative(src, file).startsWith('core/') &&
              !target.startsWith('core/'))
          ) {
            violations.push(`${relative(src, file)} -> ${name}`);
          }
        }
        function visit(node: Node) {
          if (
            (isImportDeclaration(node) || isExportDeclaration(node)) &&
            node.moduleSpecifier &&
            isStringLiteral(node.moduleSpecifier)
          )
            check(node.moduleSpecifier.text);
          if (
            isCallExpression(node) &&
            (node.expression.kind === SyntaxKind.ImportKeyword ||
              node.expression.getText(source) === 'require')
          ) {
            const argument = node.arguments[0];
            if (argument && isStringLiteral(argument)) check(argument.text);
            else violations.push(`${file}: nonliteral module import`);
          }
          node.forEachChild(visit);
        }
        visit(source);
      } finally {
        retained.dispose();
      }
    }
  } finally {
    api.close();
  }
  expect(violations).toEqual([]);
});
