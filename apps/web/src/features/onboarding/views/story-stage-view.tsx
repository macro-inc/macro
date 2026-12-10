import type { JSX } from 'solid-js';
import { StoryStage } from '../components/story-stage';
import { useOnboardingContext } from '../context/onboarding-context';
import type { StoryStep } from '../core/steps';
import type { Welcome } from '../core/team';
import { createWorkspaceAccent } from '../primitives/workspace-accent';

/** The opening slides with the persisted accent and the trust slide's star count. */
export function StoryStageView(props: {
  step: StoryStep;
  onNext: (features?: string[]) => void;
  onWorkspaceContinue: (color: string) => void;
  /** How the first slide greets the viewer. */
  welcome?: Welcome;
  children?: JSX.Element;
}) {
  const context = useOnboardingContext();
  const workspaceAccent = createWorkspaceAccent();
  const githubStars = context.createGithubStars();
  return (
    <StoryStage
      step={props.step}
      accent={workspaceAccent.accent()}
      githubStars={githubStars()}
      onSelectAccent={workspaceAccent.select}
      onNext={(features) => {
        if (features !== undefined) {
          context.track('onboarding_v4_features_selected', {
            features,
            feature_count: features.length,
            source: 'public_onboarding',
          });
        }
        props.onNext(features);
      }}
      onWorkspaceContinue={props.onWorkspaceContinue}
      welcome={props.welcome}
    >
      {props.children}
    </StoryStage>
  );
}
