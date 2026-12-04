import type { PasswordItemKind } from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';
import type { PasswordKind } from '../core/types';

/** An item template as the GraphQL schema spells it. */
export function graphqlPasswordKind(kind: PasswordKind): PasswordItemKind {
  return match(kind)
    .returnType<PasswordItemKind>()
    .with('login', () => 'LOGIN')
    .with('card', () => 'CARD')
    .with('note', () => 'NOTE')
    .with('identity', () => 'IDENTITY')
    .with('api', () => 'API')
    .with('verification_code', () => 'VERIFICATION_CODE')
    .exhaustive();
}

/**
 * An item template from the server; undefined for one this client does not
 * know yet, which its reader leaves out.
 */
export function passwordKindFromGraphql(
  kind: PasswordItemKind
): PasswordKind | undefined {
  return match(kind)
    .returnType<PasswordKind | undefined>()
    .with('LOGIN', () => 'login')
    .with('CARD', () => 'card')
    .with('NOTE', () => 'note')
    .with('IDENTITY', () => 'identity')
    .with('API', () => 'api')
    .with('VERIFICATION_CODE', () => 'verification_code')
    .exhaustive(() => undefined);
}
