// The signed-in person, without the user-info query.
export * from '../../../../lib/core/context/user';

export const useUserId = () => () => 'macro|viewer@example.com';
