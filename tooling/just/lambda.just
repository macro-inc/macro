# Lambda builds. Recipes run from the repository root.

set working-directory := '../..'

# Build all lambda functions
build-all compiler="":
    ulimit -n 10240 && just services/docx_unzip_service/build {{compiler}}
    ulimit -n 10240 && just services/call_recording_preview_service/build {{compiler}}
    ulimit -n 10240 && just services/delete_chat_service/build {{compiler}}
    ulimit -n 10240 && just services/organization_retention_service/build {{compiler}}
    ulimit -n 10240 && just services/organization_retention_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/upload_extractor_lambda_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/upload_extractor_service/build {{compiler}}
    ulimit -n 10240 && just services/worker_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/dataloss_prevention_service/build {{compiler}}
    ulimit -n 10240 && just services/search_upload_service/build {{compiler}}
    ulimit -n 10240 && just services/document_text_extractor_service/build {{compiler}}
    ulimit -n 10240 && just services/document_upload_finalizer_service/build {{compiler}}
    ulimit -n 10240 && just services/email_suppression_service/build {{compiler}}
    ulimit -n 10240 && just services/deleted_item_poller_service/build {{compiler}}
    ulimit -n 10240 && just services/email_refresh_service/build {{compiler}}
    ulimit -n 10240 && just services/user_link_cleanup_service/build {{compiler}}
    ulimit -n 10240 && just services/notification_retention_service/build {{compiler}}
    ulimit -n 10240 && just services/email_scheduled_service/build {{compiler}}
    ulimit -n 10240 && just services/email_sfs_delete_service/build {{compiler}}
    ulimit -n 10240 && just services/image_optimizer_service/build {{compiler}}
