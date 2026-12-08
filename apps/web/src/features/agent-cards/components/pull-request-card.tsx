import { MagicChipPullRequest } from '@core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest';
import { Card, CardBody } from './kit/card';

/**
 * A GitHub pull request in a message: the agent session card's pull
 * request row (status, title, line counts, Merge when it is ready) on the
 * message card surface. It opens in its PR view once Macro has synced it,
 * otherwise on GitHub.
 */
export function PullRequestCard(props: { url: string }) {
  return (
    <Card width="standard" placement="message" data-agent-card="pull-request">
      <CardBody class="flex-row items-center gap-2 p-2">
        <MagicChipPullRequest url={props.url} />
      </CardBody>
    </Card>
  );
}
