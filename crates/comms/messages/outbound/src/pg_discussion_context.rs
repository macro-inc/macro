use self::sql_types::AccessLevel;
use messages_core::{
    delivery::{DiscussionContext, DiscussionContextReader},
    models::MessageParent,
    ports::{CrmParentReader, InitiativeParentReader},
};
use sqlx::PgPool;
use uuid::Uuid;

mod sql_types;

/// Parent metadata and discussion audience facts from MacroDB.
#[derive(Clone)]
pub struct PgDiscussionContext(pub PgPool);

impl PgDiscussionContext {
    /// Add project identity and properties through their owning services.
    pub fn with_initiatives<I, P>(
        self,
        initiatives: I,
        properties: std::sync::Arc<P>,
    ) -> ParentDiscussionContext<I, P> {
        ParentDiscussionContext {
            documents: self,
            initiatives,
            crm: None,
            properties,
        }
    }

    async fn participants(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<Vec<String>, rootcause::Report> {
        Ok(sqlx::query_scalar!(
            r#"SELECT DISTINCT sender_id FROM comms_messages
            WHERE parent_entity_type = $1 AND parent_entity_id = $2 AND (id = $3 OR thread_id = $3)
                AND imported_author IS NULL"#,
            parent.entity_type(),
            parent.entity_id(),
            root
        )
        .fetch_all(&self.0)
        .await?)
    }
}

/// Parent context composed with the initiative, CRM and properties domain services.
pub struct ParentDiscussionContext<I, P> {
    documents: PgDiscussionContext,
    initiatives: I,
    crm: Option<std::sync::Arc<dyn CrmParentReader>>,
    properties: std::sync::Arc<P>,
}

impl<I: Clone, P> Clone for ParentDiscussionContext<I, P> {
    fn clone(&self) -> Self {
        Self {
            documents: self.documents.clone(),
            initiatives: self.initiatives.clone(),
            crm: self.crm.clone(),
            properties: self.properties.clone(),
        }
    }
}

impl<I, P> ParentDiscussionContext<I, P> {
    /// Add company and contact identity through the owning CRM service.
    /// Unconfigured compositions reject CRM discussion context.
    pub fn with_crm(mut self, crm: impl CrmParentReader) -> Self {
        self.crm = Some(std::sync::Arc::new(crm));
        self
    }
}

impl<I: InitiativeParentReader, P: properties_core::service::PropertiesService>
    ParentDiscussionContext<I, P>
{
    async fn initiative_context(
        &self,
        id: Uuid,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<DiscussionContext, rootcause::Report> {
        let basic = self
            .initiatives
            .read_initiative_parent(id)
            .await?
            .ok_or_else(|| rootcause::report!("initiative no longer exists"))?;
        // This machine-only read selects notification candidates. Delivery separately
        // rechecks each candidate's current parent access before exposing any content.
        let access = properties_core::model::ViewReceipt::dangerously_assert_internal_user(
            &id.to_string(),
            entity_access_core::models::EntityType::Initiative,
        );
        let assignees = match self
            .properties
            .get_system_property_value(
                &access,
                system_properties_core::model::SystemPropertyKey::Assignees,
            )
            .await?
        {
            Some(properties_types::service::property_value::PropertyValue::EntityRef(refs)) => refs
                .into_iter()
                .filter(|reference| reference.entity_type == properties_types::EntityType::User)
                .map(|reference| reference.entity_id)
                .collect(),
            _ => vec![],
        };
        Ok(DiscussionContext {
            name: basic.name,
            owners: vec![basic.owner_id.to_string()],
            file_type: None,
            is_task: false,
            participants: self.documents.participants(parent, root).await?,
            assignees,
            sender_profile_picture: None,
            link_share_access: None,
        })
    }

    async fn crm_context(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<DiscussionContext, rootcause::Report> {
        let crm = self
            .crm
            .as_ref()
            .ok_or_else(|| rootcause::report!("crm context service is not configured"))?;
        let record = crm
            .read_crm_parent(parent)
            .await?
            .ok_or_else(|| rootcause::report!("crm record no longer exists"))?;
        // A company's discussion reaches the owners of its deals, and a
        // contact's those of its company's; a contact without a company has
        // none. This machine-only read selects notification candidates;
        // delivery rechecks each candidate's current access.
        let owners = match record.company_id {
            Some(company_id) => crm.company_deal_owners(company_id).await?,
            None => vec![],
        };
        Ok(DiscussionContext {
            name: record.name,
            owners,
            file_type: None,
            is_task: false,
            participants: self.documents.participants(parent, root).await?,
            assignees: vec![],
            sender_profile_picture: None,
            link_share_access: None,
        })
    }
}

impl<I: InitiativeParentReader, P: properties_core::service::PropertiesService>
    DiscussionContextReader for ParentDiscussionContext<I, P>
{
    async fn sender_profile_picture(
        &self,
        actor: &str,
    ) -> Result<Option<String>, rootcause::Report> {
        self.documents.sender_profile_picture(actor).await
    }

    async fn context(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<DiscussionContext, rootcause::Report> {
        match parent {
            MessageParent::Initiative(id) => self.initiative_context(*id, parent, root).await,
            MessageParent::CrmCompany(_) | MessageParent::CrmContact(_) => {
                self.crm_context(parent, root).await
            }
            MessageParent::Channel(_) | MessageParent::Document(_) | MessageParent::Call(_) => {
                self.documents.context(parent, root).await
            }
        }
    }
}

impl DiscussionContextReader for PgDiscussionContext {
    async fn sender_profile_picture(
        &self,
        actor: &str,
    ) -> Result<Option<String>, rootcause::Report> {
        Ok(sqlx::query_scalar!(r#"SELECT i.profile_picture FROM macro_user_info i JOIN "User" u ON u.macro_user_id = i.macro_user_id WHERE u.id = $1"#, actor)
            .fetch_optional(&self.0).await?.flatten())
    }
    async fn context(
        &self,
        parent: &MessageParent,
        root: Uuid,
    ) -> Result<DiscussionContext, rootcause::Report> {
        let mut context = match parent {
            MessageParent::Document(_) => {
                let row = sqlx::query!(r#"SELECT d.name, d.owner, d."fileType" AS file_type,
                    (SELECT sp."linkShareAccessLevel"::"AccessLevel" FROM "DocumentPermission" dp
                        JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
                        WHERE dp."documentId" = d.id AND sp."linkShare" IN ('PUBLIC', 'TEAM')
                            AND document_id_is_guessable(d.id, d.owner) IS NOT TRUE) AS "link_share_access: AccessLevel",
                    EXISTS (SELECT 1 FROM document_sub_type s WHERE s.document_id = d.id AND s.sub_type = 'task') AS "is_task!"
                    FROM "Document" d WHERE d.id = $1 AND d."deletedAt" IS NULL"#, parent.entity_id())
                    .fetch_one(&self.0).await?;
                DiscussionContext {
                    name: row.name,
                    owners: vec![row.owner],
                    file_type: row.file_type,
                    is_task: row.is_task,
                    participants: vec![],
                    assignees: vec![],
                    sender_profile_picture: None,
                    link_share_access: row.link_share_access.map(Into::into),
                }
            }
            MessageParent::Channel(_) | MessageParent::Call(_) => {
                return Err(rootcause::report!("channel has no discussion context"));
            }
            MessageParent::Initiative(_) => {
                return Err(rootcause::report!(
                    "initiative context service is not configured"
                ));
            }
            MessageParent::CrmCompany(_) | MessageParent::CrmContact(_) => {
                return Err(rootcause::report!("crm context service is not configured"));
            }
        };
        context.participants = self.participants(parent, root).await?;
        if context.is_task {
            context.assignees = sqlx::query_scalar!(r#"SELECT ref->>'entity_id' AS "user_id!"
                FROM entity_properties p CROSS JOIN LATERAL jsonb_array_elements(p.values->'value') ref
                WHERE p.entity_type = 'TASK' AND p.entity_id = $1 AND p.property_definition_id = $2
                    AND p.values->>'type' = 'EntityReference' AND ref->>'entity_type' = 'USER'"#,
                parent.entity_id(), system_properties_core::model::SystemPropertyKey::Assignees.uuid())
                .fetch_all(&self.0).await?;
        }
        Ok(context)
    }
}

impl messages_core::delivery::DiscussionMentionSharing for PgDiscussionContext {
    async fn grant(
        &self,
        document: Uuid,
        users: Vec<String>,
        level: entity_access_core::models::AccessLevel,
    ) -> Result<(), rootcause::Report> {
        sqlx::query!(r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            SELECT $1::uuid, 'document', u.user_id, 'user', $3::"AccessLevel"
            FROM UNNEST($2::text[]) u(user_id)
            WHERE EXISTS (SELECT 1 FROM "DocumentPermission" dp JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
                JOIN "Document" d ON d.id = dp."documentId"
                WHERE dp."documentId" = $1::uuid::text AND sp."linkShare" IN ('PUBLIC', 'TEAM')
                    AND sp."linkShareAccessLevel"::"AccessLevel" = $3 AND d."deletedAt" IS NULL
                    AND document_id_is_guessable(d.id, d.owner) IS NOT TRUE)
            ON CONFLICT (entity_id, entity_type, source_id, source_type) WHERE granted_from_project_id IS NULL DO NOTHING"#,
            document, &users, AccessLevel::from(level) as _).execute(&self.0).await?;
        Ok(())
    }
}
