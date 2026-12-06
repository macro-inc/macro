// @vitest-environment node
import { readdirSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import type { Node } from 'typescript/ast';
import {
  isExportDeclaration,
  isImportDeclaration,
  isStringLiteral,
} from 'typescript/ast/is';
import { API } from 'typescript/sync';
import { expect, it } from 'vitest';

it('keeps the transitive core import graph inside the framework-free core', () => {
  const root = resolve(import.meta.dirname, '../src/core');
  const api = new API();
  try {
    for (const file of readdirSync(root, {
      recursive: true,
      encoding: 'utf8',
    }).filter((name) => name.endsWith('.ts'))) {
      const path = resolve(root, file);
      const source = api.createSourceFile(path, readFileSync(path, 'utf8'));
      try {
        function visit(node: Node) {
          if (
            (isImportDeclaration(node) || isExportDeclaration(node)) &&
            node.moduleSpecifier &&
            isStringLiteral(node.moduleSpecifier)
          ) {
            const specifier = node.moduleSpecifier.text;
            if (specifier === 'perfect-freehand') {
              expect(file).toBe('shapes/pencil.ts');
              return;
            }
            if (specifier === 'fractional-indexing') {
              expect(file).toBe('ordering.ts');
              return;
            }
            expect(specifier.startsWith('.')).toBe(true);
            expect(
              resolve(dirname(path), specifier).startsWith(`${root}/`)
            ).toBe(true);
          }
          node.forEachChild(visit);
        }
        visit(source.sourceFile);
      } finally {
        source.dispose();
      }
    }
  } finally {
    api.close();
  }
});
