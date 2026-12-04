import { $ } from 'bun';

await $`openapi-ts`;

// Keep generated blank lines consistent with repository whitespace checks.
for await (const path of new Bun.Glob('generated/**/*.ts').scan()) {
  const file = Bun.file(path);
  const content = await file.text();
  const normalized = content.replace(/^[\t ]+$/gm, '');

  if (normalized !== content) {
    await Bun.write(file, normalized);
  }
}
