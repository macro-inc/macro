import { describe, expect, it } from 'vitest';
import { capturedDiffExcerpt } from './captured-diff-excerpt';
import { parsePatch } from './model/patch';

describe('captured diff excerpt', () => {
  it('keeps only the selected hunk and rebases its lines', () => {
    const file = parsePatch(`diff --git a/a.ts b/a.ts
--- a/a.ts
+++ b/a.ts
@@ -1 +1,2 @@
-old
+new
+extra
@@ -8 +9 @@
-before
+after
`).get('a.ts');
    const hunk = file?.hunks[0];
    if (!file || !hunk) throw new Error('Missing captured hunk');
    const excerpt = capturedDiffExcerpt(file, hunk);
    expect(excerpt.hunks).toHaveLength(1);
    expect(excerpt.hunks[0]?.additionLineIndex).toBe(0);
    expect(excerpt.hunks[0]?.deletionLineIndex).toBe(0);
    expect(excerpt.additionLines).toContain('new\n');
    expect(excerpt.additionLines).not.toContain('after\n');
    expect(excerpt.deletionLines).not.toContain('before\n');
  });
});
