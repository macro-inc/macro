import { FileTypeMap } from '@service-storage/fileTypeMap';
import type {
  GraphqlAgentSessionLiteral,
  GraphqlCalendarEventLiteral,
  GraphqlCallLiteral,
  GraphqlCallStatus,
  GraphqlChannelLiteral,
  GraphqlChannelThreadLiteral,
  GraphqlChatLiteral,
  GraphqlCrmAssociation,
  GraphqlCrmCompanyLiteral,
  GraphqlCrmContactLiteral,
  GraphqlCrmScope,
  GraphqlDatabaseLiteral,
  GraphqlDocumentLiteral,
  GraphqlEmailLiteral,
  GraphqlEmailValue,
  GraphqlEntityFilterAst,
  GraphqlFilterPropertiesLiteral,
  GraphqlForeignEntityLiteral,
  GraphqlFormLiteral,
  GraphqlGithubPullRequestLiteral,
  GraphqlGithubPullRequestReviewStatus,
  GraphqlGithubPullRequestState,
  GraphqlInitiativeLiteral,
  GraphqlProjectLiteral,
  SoupInitialInput as GraphqlSoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';

/** A GraphQL Soup filter expression over one entity type's literals. */
export type GraphqlExpr<TLiteral> =
  | { and: { left: GraphqlExpr<TLiteral>; right: GraphqlExpr<TLiteral> } }
  | { or: { left: GraphqlExpr<TLiteral>; right: GraphqlExpr<TLiteral> } }
  | { not: GraphqlExpr<TLiteral> }
  | { literal: TLiteral };

/**
 * A filter expression before it is sent: operators keep their operands
 * unencoded, so expressions can still be joined and regrouped, and a leaf is
 * an encoded expression the regrouping never enters. Each node carries the
 * JSON depth it encodes to.
 */
export type FilterTree<TLiteral> =
  | {
      readonly op: 'and' | 'or';
      readonly left: FilterTree<TLiteral>;
      readonly right: FilterTree<TLiteral>;
      readonly depth: number;
    }
  | {
      readonly op: 'not';
      readonly operand: FilterTree<TLiteral>;
      readonly depth: number;
    }
  | {
      readonly op: 'leaf';
      readonly expr: GraphqlExpr<TLiteral>;
      readonly depth: number;
    };

type AssociativeOperator = 'and' | 'or';

/**
 * A Soup request with no GraphQL translation. `reason` is fixed text, never
 * a filter value or an unrecognized key, so it may go to telemetry; a
 * rejected value or key appears only in `message`.
 */
export class UnsupportedGraphqlSoupError extends Error {
  constructor(
    readonly reason: string,
    rejected: unknown[] = []
  ) {
    super(
      [`Unsupported GraphQL Soup AST: ${reason}`, ...rejected.map(String)].join(
        ' '
      )
    );
    this.name = 'UnsupportedGraphqlSoupError';
  }
}

/** Rejects the request; `rejected` values stay out of `reason`. */
export function unsupported(reason: string, ...rejected: unknown[]): never {
  throw new UnsupportedGraphqlSoupError(reason, rejected);
}

/**
 * The server rejects a `filters` value nested deeper than 64 JSON levels
 * (`graphql_soup_filter_input::MAX_FILTER_DEPTH`), and `filters` wraps an
 * expression in at most two of them (`emailFilter.tree`).
 */
const MAX_EXPR_DEPTH = 62;

export function jsonDepth(value: unknown): number {
  if (typeof value !== 'object' || value === null) return 1;
  let deepest = 0;
  for (const child of Object.values(value))
    deepest = Math.max(deepest, jsonDepth(child));
  return 1 + deepest;
}

/** An encoded expression, kept whole when the tree is regrouped. */
export function leafTree<TLiteral>(
  expr: GraphqlExpr<TLiteral>
): FilterTree<TLiteral> {
  return { op: 'leaf', expr, depth: jsonDepth(expr) };
}

export function literalTree<TLiteral>(literal: TLiteral): FilterTree<TLiteral> {
  return leafTree({ literal });
}

export function notTree<TLiteral>(
  operand: FilterTree<TLiteral>
): FilterTree<TLiteral> {
  return { op: 'not', operand, depth: operand.depth + 1 };
}

export function joinTrees<TLiteral>(
  op: AssociativeOperator,
  left: FilterTree<TLiteral>,
  right: FilterTree<TLiteral>
): FilterTree<TLiteral> {
  // `{and: {left, right}}`: two levels above the deeper operand.
  return { op, left, right, depth: Math.max(left.depth, right.depth) + 2 };
}

/** Joins `trees` right-nested, `a op (b op c)`, as filter builders chain. */
export function chainTrees<TLiteral>(
  op: AssociativeOperator,
  trees: readonly FilterTree<TLiteral>[]
): FilterTree<TLiteral> {
  if (trees.length === 0) unsupported('expected one literal field, got 0');
  return trees.reduceRight((acc, tree) => joinTrees(op, tree, acc));
}

/** Flattens nested uses of one operator into its operands, in order. */
function collectOperands<TLiteral>(
  tree: FilterTree<TLiteral>,
  op: AssociativeOperator,
  operands: FilterTree<TLiteral>[]
): FilterTree<TLiteral>[] {
  if (tree.op !== op) {
    operands.push(tree);
    return operands;
  }
  collectOperands(tree.left, op, operands);
  return collectOperands(tree.right, op, operands);
}

function joinBalanced<TLiteral>(
  op: AssociativeOperator,
  operands: readonly FilterTree<TLiteral>[]
): FilterTree<TLiteral> {
  if (operands.length === 1) return operands[0];
  const middle = Math.ceil(operands.length / 2);
  return joinTrees(
    op,
    joinBalanced(op, operands.slice(0, middle)),
    joinBalanced(op, operands.slice(middle))
  );
}

function balanceOperatorRuns<TLiteral>(
  tree: FilterTree<TLiteral>
): FilterTree<TLiteral> {
  if (tree.op === 'leaf') return tree;
  if (tree.op === 'not') return notTree(balanceOperatorRuns(tree.operand));
  return joinBalanced(
    tree.op,
    collectOperands(tree, tree.op, []).map(balanceOperatorRuns)
  );
}

function encode<TLiteral>(tree: FilterTree<TLiteral>): GraphqlExpr<TLiteral> {
  if (tree.op === 'leaf') return tree.expr;
  if (tree.op === 'not') return { not: encode(tree.operand) };
  const operands = { left: encode(tree.left), right: encode(tree.right) };
  return tree.op === 'and' ? { and: operands } : { or: operands };
}

/**
 * Encodes a filter tree. Filter builders chain clauses one-sidedly and each
 * and/or adds two JSON levels, so about thirty clauses (the Channels view
 * looking up labelled channels by id) exceed the server's depth limit. Those
 * expressions are regrouped into balanced trees; expressions that already fit
 * keep their shape, so their variables and normalized-cache entries stay the
 * same.
 */
function graphqlExpr<TLiteral>(
  tree: FilterTree<TLiteral>
): GraphqlExpr<TLiteral> {
  return encode(tree.depth > MAX_EXPR_DEPTH ? balanceOperatorRuns(tree) : tree);
}

/** Applications whose files the Other association leaves out. */
const NAMED_APPS = [
  'write',
  'pdf',
  'md',
  'canvas',
  'artifact',
  'code',
  'video',
];

/**
 * A document file association (`assoc:<app>`) as the file types it covers.
 * Matches `item_filters::ast::document::other`; the Files Other category adds
 * its own image/document/video exclusions on top of this association.
 */
export function fileAssociationExpr(
  value: unknown
): GraphqlExpr<GraphqlDocumentLiteral> {
  if (typeof value !== 'string' || !value.startsWith('assoc:'))
    unsupported('invalid file association');
  const association = value.slice('assoc:'.length);
  const types = Object.values(FileTypeMap);
  if (
    association !== 'other' &&
    !types.some((type) => type.app === association)
  )
    unsupported('unknown file association', association);
  const extensions = [
    ...new Set(
      types
        .filter((type) =>
          association === 'other'
            ? !NAMED_APPS.includes(type.app)
            : type.app === association
        )
        .map((type) => type.extension)
    ),
  ];
  const balanced = (
    start: number,
    end: number
  ): GraphqlExpr<GraphqlDocumentLiteral> => {
    if (end - start === 1) return { literal: { fileType: extensions[start] } };
    const middle = Math.floor((start + end) / 2);
    return {
      or: { left: balanced(start, middle), right: balanced(middle, end) },
    };
  };
  // Balanced expansion keeps large Code/Other sets within the AST depth budget.
  return extensions.length
    ? balanced(0, extensions.length)
    : { literal: { id: '00000000-0000-0000-0000-000000000000' } };
}

export function mapBoolean(value: unknown, field: string): boolean {
  if (typeof value !== 'boolean') unsupported(`${field} must be boolean`);
  return value;
}

export function mapString(value: unknown, field: string): string {
  if (typeof value !== 'string') unsupported(`${field} must be string`);
  return value;
}

export function mapNotificationState(value: unknown) {
  return match(value)
    .with('unseen', () => 'UNSEEN' as const)
    .with('seen', () => 'SEEN' as const)
    .with('done', () => 'DONE' as const)
    .otherwise(() => unsupported('notification state', value));
}

export function mapDocumentSubType(
  value: unknown
): 'TASK' | 'SNIPPET' | 'SKILL' {
  return match(mapString(value, 'subType'))
    .with('task', () => 'TASK' as const)
    .with('snippet', () => 'SNIPPET' as const)
    .with('skill', () => 'SKILL' as const)
    .otherwise((subType) =>
      unsupported('unsupported document subType', subType)
    );
}

export function mapChannelType(
  value: unknown
): 'PUBLIC' | 'PRIVATE' | 'DIRECT_MESSAGE' | 'TEAM' {
  return match(mapString(value, 'channelType'))
    .with('public', () => 'PUBLIC' as const)
    .with('private', () => 'PRIVATE' as const)
    .with('direct_message', () => 'DIRECT_MESSAGE' as const)
    .with('team', () => 'TEAM' as const)
    .otherwise((channelType) =>
      unsupported('unsupported channelType', channelType)
    );
}

export function mapEmailShared(value: unknown): 'EXCLUDE' | 'INCLUDE' | 'ONLY' {
  return match(mapString(value, 'shared'))
    .with('exclude', () => 'EXCLUDE' as const)
    .with('include', () => 'INCLUDE' as const)
    .with('only', () => 'ONLY' as const)
    .otherwise((shared) =>
      unsupported('unsupported shared email filter', shared)
    );
}

const GRAPHQL_CALL_STATUSES = [
  'ATTENDED',
  'MISSED',
  'UNATTENDED',
] as const satisfies readonly GraphqlCallStatus[];

export function mapCallStatus(value: unknown): GraphqlCallStatus {
  const status = mapString(value, 'status');
  const known = GRAPHQL_CALL_STATUSES.find((candidate) => candidate === status);
  if (!known) unsupported('call status', status);
  return known;
}

export function mapEmailAttachment(value: unknown) {
  return match(value)
    .with('pdf', () => 'PDF' as const)
    .with('image', () => 'IMAGE' as const)
    .with('document', () => 'DOCUMENT' as const)
    .otherwise(() => unsupported('email attachment kind', value));
}

export function mapGithubPullRequestState(
  value: unknown
): GraphqlGithubPullRequestState {
  const state = mapString(value, 'status');
  if (state === 'open') return 'OPEN';
  if (state === 'closed') return 'CLOSED';
  if (state === 'merged') return 'MERGED';
  unsupported('unsupported pull request status', state);
}

export function mapGithubPullRequestReviewStatus(
  value: unknown
): GraphqlGithubPullRequestReviewStatus {
  const status = mapString(value, 'reviewStatus');
  if (status === 'none') return 'NONE';
  if (status === 'required') return 'REQUIRED';
  if (status === 'approved') return 'APPROVED';
  if (status === 'changes_requested') return 'CHANGES_REQUESTED';
  unsupported('unsupported pull request review status', status);
}

export function mapEmailView(
  view: string | undefined
): GraphqlSoupInitialInput['emailView'] {
  return match(view)
    .with('inbox', () => 'INBOX' as const)
    .with('drafts', () => 'DRAFTS' as const)
    .with('sent', () => 'SENT' as const)
    .with('all', () => 'ALL' as const)
    .with('spam', () => 'SPAM' as const)
    .with('trash', () => 'TRASH' as const)
    .with(undefined, () => undefined)
    .otherwise(() => unsupported('email view', view));
}

/** The literal each target's GraphQL filter holds, by target (`df`, `ef`, ...). */
export type GraphqlTargetLiterals = {
  calf: GraphqlCalendarEventLiteral;
  df: GraphqlDocumentLiteral;
  pf: GraphqlProjectLiteral;
  if: GraphqlInitiativeLiteral;
  cf: GraphqlChatLiteral;
  ef: GraphqlEmailLiteral;
  chanf: GraphqlChannelLiteral;
  cthf: GraphqlChannelThreadLiteral;
  callf: GraphqlCallLiteral;
  ccf: GraphqlCrmCompanyLiteral;
  crmf: GraphqlCrmContactLiteral;
  fef: GraphqlForeignEntityLiteral;
  ghprf: GraphqlGithubPullRequestLiteral;
  asf: GraphqlAgentSessionLiteral;
  propf: GraphqlFilterPropertiesLiteral;
  /** Databases and forms are opt-in: a query without these lists none. */
  dbf: GraphqlDatabaseLiteral;
  formf: GraphqlFormLiteral;
};

/** Each target's filter before it is encoded. */
export type GraphqlTargetTrees = {
  [T in keyof GraphqlTargetLiterals]?: FilterTree<GraphqlTargetLiterals[T]>;
};

declare const crmScopedEmailBrand: unique symbol;

/**
 * A CRM scope and the email tree it is sent with. Only `crmScopedEmail` can
 * build one (the brand is not exported), so the scope is never sent without
 * its tree.
 */
export type CrmScopedEmail = {
  readonly crmScope: GraphqlCrmScope;
  readonly tree: FilterTree<GraphqlEmailLiteral>;
  readonly [crmScopedEmailBrand]: true;
};

/** Mail with `value` in any direction, shaped as the server's `any_direction`. */
function anyDirection(
  value: GraphqlEmailValue
): FilterTree<GraphqlEmailLiteral> {
  const leaf = (literal: GraphqlEmailLiteral) => literalTree(literal);
  return joinTrees(
    'or',
    joinTrees('or', leaf({ sender: value }), leaf({ cc: value })),
    joinTrees('or', leaf({ bcc: value }), leaf({ recipient: value }))
  );
}

/**
 * A CRM-scoped email filter, built as the server's `expand_crm_scope` builds
 * it: the values lowercased, one any-direction tree per value, ORed
 * left to right, then ANDed after the caller's tree, so CRM inputs keep the
 * same scope and filter pair as before. Undefined for an empty list, which
 * sets no scope; domains and addresses together are refused, as the server
 * refuses them.
 */
export function crmScopedEmail(
  scope: { domains?: readonly string[]; addresses?: readonly string[] },
  callerTree?: FilterTree<GraphqlEmailLiteral>
): CrmScopedEmail | undefined {
  const domains = scope.domains?.length ? scope.domains : undefined;
  const addresses = scope.addresses?.length ? scope.addresses : undefined;
  if (domains && addresses) unsupported('CRM domains and addresses together');
  const values = (domains ?? addresses)?.map((value) => value.toLowerCase());
  if (!values) return undefined;
  const scopeTree = values
    .map((value) =>
      anyDirection(domains ? { domain: value } : { complete: value })
    )
    .reduce((left, right) => joinTrees('or', left, right));
  return {
    crmScope: domains ? { domains: values } : { addresses: values },
    tree: callerTree ? joinTrees('and', callerTree, scopeTree) : scopeTree,
  } as CrmScopedEmail;
}

/** The filters beside the per-target trees. */
export type GraphqlFilterOptions = {
  favoritesOnly?: boolean;
  crmAssociation?: GraphqlCrmAssociation;
  /** Takes the email target's place; the tree already holds its filter. */
  crmScopedEmail?: CrmScopedEmail;
};

/**
 * Encodes each target's filter tree as the GraphQL `filters` input,
 * regrouping any expression over the depth limit. Keys keep a fixed order,
 * which live lists' input keys depend on.
 */
export function graphqlTargetFilters(
  trees: GraphqlTargetTrees,
  options: GraphqlFilterOptions = {}
): GraphqlEntityFilterAst {
  const filters: GraphqlEntityFilterAst = {};
  if (options.favoritesOnly !== undefined)
    filters.favoritesOnly = options.favoritesOnly;
  if (options.crmAssociation) filters.crmAssociation = options.crmAssociation;
  if (trees.calf) filters.calendarEventFilter = graphqlExpr(trees.calf);
  if (trees.df) filters.documentFilter = graphqlExpr(trees.df);
  if (trees.pf) filters.projectFilter = graphqlExpr(trees.pf);
  if (trees.if) filters.initiativeFilter = graphqlExpr(trees.if);
  if (trees.cf) filters.chatFilter = graphqlExpr(trees.cf);
  const scoped = options.crmScopedEmail;
  if (scoped) {
    if (trees.ef) unsupported('a CRM scope beside a separate email filter');
    filters.emailFilter = {
      crmScope: scoped.crmScope,
      tree: graphqlExpr(scoped.tree),
    };
  } else if (trees.ef) {
    filters.emailFilter = { tree: graphqlExpr(trees.ef) };
  }
  if (trees.chanf) filters.channelFilter = graphqlExpr(trees.chanf);
  if (trees.cthf) filters.channelThreadFilter = graphqlExpr(trees.cthf);
  if (trees.callf) filters.callFilter = graphqlExpr(trees.callf);
  if (trees.ccf) filters.crmCompanyFilter = graphqlExpr(trees.ccf);
  if (trees.crmf) filters.crmContactFilter = graphqlExpr(trees.crmf);
  if (trees.fef) filters.foreignEntityFilter = graphqlExpr(trees.fef);
  if (trees.ghprf) filters.githubPullRequestFilter = graphqlExpr(trees.ghprf);
  if (trees.asf) filters.agentSessionFilter = graphqlExpr(trees.asf);
  if (trees.propf) filters.propertiesFilter = graphqlExpr(trees.propf);
  if (trees.dbf) filters.databaseFilter = graphqlExpr(trees.dbf);
  if (trees.formf) filters.formFilter = graphqlExpr(trees.formf);
  return filters;
}
