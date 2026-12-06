# user_language

Each person's interface language (`"User".language`), served at
`/user/language` by authentication_service. The team default is
`team.language` in `crates/accounts/teams`; the web app picks the person's language,
else the team's, else the browser's when offered, else English. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- A new language is a `model_user::Language` variant, then regenerated web and
  SDK clients, `apps/web/src/lib/i18n/languages.ts` and a `locales/<tag>.ts`
  translation.
