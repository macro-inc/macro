# Google Drive verification application, as filled in

Read off the Google Auth Platform console for `macro-connect-drive`, signed in as connect@macro.com, 2026-11-10 ~17:00Z. Every value below is copied verbatim from the console unless marked otherwise. Nothing was changed and nothing is submitted: Verification Center says "Your app's data access is not verified" with "Prepare for verification" still offered. Submit waits on Eric's ok. Record and reasoning: [google.md](google.md#filing-package-drive).

## Status

- Branding: "Your branding has been verified and is being shown to users."
- Data access: "Your app's data access is not verified. Verification is required because your app requests sensitive or restricted scopes."
- Audience: In production, External, 2 users / 100 user cap.

## Branding

| Field | Value |
| --- | --- |
| App name | Macro Connect |
| User support email | connect@macro.com |
| App logo | Uploaded ([google-consent-logo.png](assets/google-consent-logo.png), Macro's mark) |
| Application home page | https://connect.macro.com/ |
| Application privacy policy link | https://connect.macro.com/privacy |
| Application terms of service link | https://connect.macro.com/terms |
| Authorized domain 1 | macro.com |
| Developer contact email | connect@macro.com |

## OAuth client

One client on the project: "Macro Connect Drive", Web application, created Nov 5, 2026, client ID `888284517869-hpj7...` (truncated by the console).

## Data Access

**Scopes.** Non-sensitive: none. Sensitive: none. Restricted (Drive scopes):

| Scope | User-facing description |
| --- | --- |
| `.../auth/drive` | See, edit, create, and delete all of your Google Drive files |

**What features will you use?** Drive productivity

**How will the scopes be used?** (990 / 1000)

> Macro's assistant searches, reads, edits, and trashes Drive files a user asks about, including files made long before connecting. Example: "find the Q3 plan and change the launch date to June." The user asks by description, so no file has been picked at that moment. drive.readonly can't change or trash anything, and users ask for exactly that on files they already have. drive.file alone fails, tested 2026-11-04: search did not list a document made in Drive's interface, and reading it returned "Requested entity was not found." Trash stays recoverable for 30 days; no tool permanently deletes a user's file. Reading a PDF, Office, or image file makes a temporary copy, then deleted. Calls serve the user's own assistant session or a routine they set up. Macro Connect stores no file content. Macro sends results to the conversation's AI model providers and keeps them in its history. Macro's privacy policy applies Limited Use and excludes this data from training generalized AI models.

**YouTube link:** https://youtu.be/6rXbjreI4-E

## Never filled in

- **Additional info** on the submit page. Google's form holds nothing there until Confirm, so it's empty. Drafted text, typed only at Submit:

  > Macro Connect is the OAuth connection service for Macro (macro.com), an AI workspace from the same company: a user connects Google Drive in Macro's settings, then asks Macro's assistant to find, read, edit, create, or trash their files, and Macro Connect stores the tokens encrypted and makes those Drive and Docs calls only for the user's own assistant sessions and routines.

- **Application type** ("Productivity and education") is in the record's draft but wasn't seen as its own field on the saved page; if the submit flow asks for it, that's the answer.
- Anything else the submit flow asks after "Prepare for verification": not opened, since opening it is the start of filing.
