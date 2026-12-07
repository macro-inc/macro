# Local databases: Postgres and Redis containers, the MacroDB database
# (create, migrate, drop, reset), and the databases tests run against.
# Recipes run from the repository root.

set working-directory := '../..'
set positional-arguments

import 'vars.just'
import 'database.just'

# Creates the docker networks then runs the databases
# This is used when initializing your databases
[doc("Create the Docker networks, then start Postgres and Redis.")]
up *ARGS:
    just stack networks
    {{ database_compose }} up postgres redis --wait {{ ARGS }}

# Start the databases, create and migrate MacroDB, then stop the containers.
setup-local:
    # run dbs detached
    just db up -d
    just db create
    just db migrate
    @echo "Local databases initialized"
    {{ database_compose }} stop

# Create the local MacroDB database.
create:
    just crates/macro_db/macro_db_client/create_db

# Apply MacroDB's migrations to the local database.
migrate:
    just crates/macro_db/macro_db_client/migrate_db

# Drop the local MacroDB database; flags go to `sqlx database drop` (e.g. -y -f).
drop *FLAGS:
    just crates/macro_db/macro_db_client/drop_db {{ FLAGS }}

# Drop, recreate and migrate the local MacroDB database.
reset:
    just crates/macro_db/macro_db_client/reset_db

# Create and migrate the local MacroDB database.
setup-macrodb:
    just db create
    just db migrate

# Initialize the local databases (CI runs this before the Rust tests).
init: setup-macrodb

# Copies over necessary .env files for sqlx tests
[doc("Write DATABASE_URL into the .env of every crate whose tests check queries live.")]
test-envs:
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/contacts/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/delete_chat_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_sfs_delete_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/routines/scheduled_action/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/notifications/notification_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/notifications/notification/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/macro_db/macro_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/email_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_refresh_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/comms_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/document_text_extractor_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_trigger_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/sha_cleanup_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/roles_and_permissions/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/accounts/teams/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/frecency/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/favorites/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/reminders/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/slack_integration/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/slack_import_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/accounts/user_api_key/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/search/soup/soup/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/email/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/system_properties/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/properties/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/search/name_search/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_scheduled_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/saved_views/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/channels/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/channels/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/documents/documents/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/folder/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/foreign_entity/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/platform/events/stream/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/github/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/project/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/referral/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/ai_chat/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/primitives/memory/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/ai_usage/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/call/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access_management/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/accounts/mobile_welcome_email_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/registry/entity_registry/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/registry/entity_registry_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/connectors/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/document_storage_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/tasks/task_dedup/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/crm/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/cloud_agents/bots/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/call_recording_preview_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/share_permission_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/ai_billing/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/webhook/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/calendar/calendar_events/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_service/.env

# Migrate template1 so each `#[sqlx::test]` database starts with the macrodb schema:
# Postgres clones template1 for every CREATE DATABASE, which leaves the test migrator
# nothing to apply. Every database created on this server afterwards gets the schema
# too, so only run it against a Postgres dedicated to one checkout, such as CI's.
[doc("Migrate template1 so each #[sqlx::test] database starts with the MacroDB schema.")]
test-template:
    cd crates/macro_db/macro_db_client && sqlx migrate run --database-url {{ replace(DATABASE_URL, "/macrodb", "/template1") }}
