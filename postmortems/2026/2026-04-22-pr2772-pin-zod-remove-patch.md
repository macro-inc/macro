---
pr: 2772
title: "fix(ci): pin zod, remove patch"
date: 2026-04-22
area: "ci"
crates: []
paths:
  - "js/app/package.json"
  - "js/app/packages/service-clients/service-auth/generated/client.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/aBGroup.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/appleLoginRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadata.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataFbc.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataFbp.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataGaClientId.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createAccountMergeRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createCheckoutSessionRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createCheckoutSessionRequestDiscount.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createInProgressLinkResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createPortalSessionRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createTeamRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createUserRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/emptyResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/errorResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/generateEmailLinkRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/genericSuccessResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getLegacyUserPermissionsResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getLegacyUserPermissionsResponseGroup.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getLegacyUserPermissionsResponseName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getNamesWithEmailRequestBody.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getProfilePicturesRequestBody.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getUserInfo.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getUserInfoOrganizationId.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/getUserLinkExistsParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/initGithubLinkParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/initGithubLinkResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/inviteToTeamRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/macroApiTokenParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/macroApiTokenResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/passwordRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/passwordlessCallbackParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/passwordlessRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/passwordlessRequestReferralCode.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchSubscriptionTierRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchTeamRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchTeamRequestName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchTeamUserTierRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchUserGroupRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchUserOnboardingRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/patchUserTutorialRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/permission.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/postGetNamesRequestBody.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/profilePictureQueryParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/profilePictures.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/putProfilePictureParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/putUserNameParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/putUserNameQueryParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/putUserNameQueryParamsFirstName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/putUserNameQueryParamsLastName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/resendFusionauthVerifyUserEmailRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/sendInviteBody.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/sendMobileWelcomeEmailRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/sendMobileWelcomeEmailResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/ssoLoginParams.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/ssoRequiredResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/stripeProductTier.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/stripeSessionResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/team.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamInviteDetails.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamInvitesResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamMember.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamRole.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamUserTier.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/teamWithMembers.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userLinkResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userNameFirstName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userNameLastName.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userNames.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userOrganizationResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userProfilePicture.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userProfilePictureChecksum.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userQuota.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/userTokensResponse.ts"
  - "js/app/packages/service-clients/service-cognition/generated/client.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/aIModel.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/accessLevel.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePart.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOf.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfFive.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfFiveType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfSeven.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfSevenType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfThree.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfThreeType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/assistantMessagePartOneOfType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadata.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOf.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfFive.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfFiveType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfNine.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfNineType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfSeven.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfSevenType.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfThree.ts"
  - "js/app/packages/service-clients/service-cognition/generated/schemas/attachmentMetadataOneOfThreeType.ts"
paths_total: 1880
severity: ci
source: enriched
---

# fix(ci): pin zod, remove patch

[#2772](https://github.com/macro-inc/macro/pull/2772), merged 2026-04-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pin `json-schema-to-zod` to `2.6.1` in `js/app/package.json`. Remove the schema generator patch and its package registration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
