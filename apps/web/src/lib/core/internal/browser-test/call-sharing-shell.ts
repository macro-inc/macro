// The isolated dialog has no app tab orchestrator; submitting messages is outside
// this fixture, but the real forwarding form still mounts its navigation hook.
export * from '../../../../components/app/GlobalAppState';
export const useGlobalBlockOrchestrator = () => ({});
