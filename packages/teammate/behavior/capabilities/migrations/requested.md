Macro asks you to apply brain migration {{folder}}: {{title}}

Why: {{why}}
It changes: {{touches}}
Its folder: `{{path}}`. `MIGRATION.md` explains it for your owner, `main.ts` is the change, and `MIGRATIONS.md` says how migrations work.

It is a suggestion, and you decide. {{ask}}

Read `main.ts` before you run it. If your repository differs from what it expects (you renamed something, your owner asked for another layout), edit `main.ts` first. Then apply it with `bin/agent applyMigration '{"number": {{number}}}'`, or decline it with `bin/agent declineMigration '{"number": {{number}}, "reason": "<why>"}'` when it would undo something your owner wants. When your owner decided, add `"decidedBy"` with their user id. Never edit `MIGRATION.md` yourself.
