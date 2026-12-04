---
pr: 281
title: "fix: hide search results with no metadata"
date: 2025-11-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/command/useChatItems.ts"
  - "js/app/packages/app/component/command/useDocumentItems.ts"
  - "js/app/packages/app/component/command/useSearchItems.ts"
  - "js/app/packages/macro-entity/src/queries/search.ts"
severity: user-facing
source: backfilled
---

# fix: hide search results with no metadata

[#281](https://github.com/macro-inc/macro/pull/281), merged 2025-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this is an issue with older docs that haven't been removed from the search index and are hard deleted so they don't have deleted at or any metadata at all for that matter. e.g. 

```
     {
            "type": "document",
            "metadata": null,
            "id": "64d19af1-02f3-4c5a-add8-8475f6538288",
            "name": "2 DP Compare ",
            "owner_id": "macro|user@example.com",
            "document_id": "64d19af1-02f3-4c5a-add8-8475f6538288",
            "document_name": "2 DP Compare ",
            "file_type": "docx",
            "document_search_results": [
                {
                    "node_id": "3",
                    "highlight": {
                        "content": [
                            " <macro_em>CREDIT</macro_em> <macro_em>AGREEMENT</macro_em>\r\nTHIS <macro_em>AGREEMENT</macro_em> is made as of August 22nd, 2022\r\nBETWEEN :\r\nALVAREZ & MARSAL"
                        ]
                    },
                    "raw_content": null,
                    "updated_at": 1763492297,
                    "score": 852650.06
                }
            ]
        },
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
