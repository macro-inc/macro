import type { Danger } from '../browser/danger.ts';
import type { ApprovalView } from './wire.ts';

/** A screenshot stored for a card: a static file people's browsers load. */
export type StoredShot = {
  readonly fileId: string;
  readonly width: number;
  readonly height: number;
};

/** What the approvals area adds to the context, under one name. */
export type ApprovalsPorts = {
  /** Asks the people of a channel; an open request just like it is answered instead of a new one. */
  readonly ask: (request: {
    readonly channelId: string;
    readonly danger: Danger;
    readonly question: string;
    readonly screenshot: StoredShot | null;
  }) => Promise<ApprovalView>;
  readonly get: (requestId: string) => Promise<ApprovalView | undefined>;
  /** Uses up an approved request for one action of `danger`: false when it can't be (not approved, other danger, expired, used). */
  readonly use: (requestId: string, danger: Danger) => Promise<boolean>;
  /** Stores a screenshot from the browser (a PNG at `path`) for a card. */
  readonly store: (shot: {
    readonly path: string;
    readonly width: number;
    readonly height: number;
  }) => Promise<StoredShot>;
  /** The DM with the agent's owner, where a request goes unless it names a channel. */
  readonly ownerChannel: () => Promise<string>;
  /** The schedule that checks pending requests: on while any is pending. */
  readonly polling: {
    readonly ensure: () => Promise<void>;
    readonly stop: () => Promise<void>;
  };
  /** Approval requests people answered, as the hints arrive. Empty in a script's process. */
  readonly answers: () => AsyncIterable<ApprovalAnswerHint>;
};

/** The hint that a person answered an approval request card. */
export type ApprovalAnswerHint = { readonly requestId: string };
