//! Implementation for repositories using pgpool

#[cfg(test)]
mod test;

use std::collections::HashSet;

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;

use roles_and_permissions_core::{
    model::{Permission, PermissionId, RoleId, UserRolesAndPermissionsError},
    port::UserRolesAndPermissionsRepository,
};

/// The MacroDB struct is a wrapper around sqlx::PgPool connected to macrodb.
#[derive(Debug, Clone)]
pub struct MacroDB {
    /// The underlying sqlx::PgPool connected to macrodb.
    pool: PgPool,
}

impl MacroDB {
    /// Create a new instance of MacroDB
    pub fn new(pool: PgPool) -> MacroDB {
        MacroDB { pool }
    }

    /// Add roles to the user
    async fn add_roles_to_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        roles: &[impl ToString],
    ) -> Result<(), UserRolesAndPermissionsError> {
        let roles = roles.iter().map(|r| r.to_string()).collect::<Vec<_>>();

        sqlx::query!(
            r#"
                INSERT INTO "RolesOnUsers" ("userId", "roleId")
                SELECT $1, unnest($2::text[])
                ON CONFLICT DO NOTHING
            "#,
            user_id.as_ref(),
            &roles
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(())
    }

    /// Remove roles from the user
    async fn remove_roles_from_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        roles: &[impl ToString],
    ) -> Result<(), UserRolesAndPermissionsError> {
        let roles = roles.iter().map(|r| r.to_string()).collect::<Vec<_>>();
        sqlx::query!(
            r#"
                DELETE FROM "RolesOnUsers"
                WHERE "userId" = $1 AND "roleId" IN (SELECT unnest($2::text[]))
            "#,
            user_id.as_ref(),
            &roles
        )
        .execute(&self.pool)
        .await
        .map_err(map_sqlx_error)?;

        Ok(())
    }

    /// Get the current permissions for a user
    async fn get_user_permissions(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<Permission>, UserRolesAndPermissionsError> {
        let user_permissions: Vec<Permission> = sqlx::query!(
            r#"
        SELECT
          rp."permissionId" AS id,
          p."description" AS description
        FROM
          "User" u
        INNER JOIN
          "RolesOnUsers" ru ON u.id = ru."userId"
        INNER JOIN
          "RolesOnPermissions" rp ON ru."roleId" = rp."roleId"
        INNER JOIN
          "Permission" p ON rp."permissionId" = p.id
        WHERE
          u.id = $1
        "#,
            user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?
        .into_iter()
        .filter_map(|r| {
            let permission_id: Option<PermissionId> = r.id.parse().ok();
            if let Some(permission_id) = permission_id {
                Some(Permission::new(permission_id, r.description))
            } else {
                tracing::warn!(permission_id=%r.id, "unknown permission id");
                None
            }
        })
        .collect();

        let user_permissions = user_permissions.into_iter().collect::<HashSet<_>>();

        Ok(user_permissions)
    }
}

// The adapter owns SQLx conversion; the domain error stays independent of storage.
fn map_sqlx_error(e: sqlx::Error) -> UserRolesAndPermissionsError {
    match e {
        sqlx::Error::RowNotFound => UserRolesAndPermissionsError::UserDoesNotExist,
        _ => UserRolesAndPermissionsError::StorageLayerError(e.into()),
    }
}

impl UserRolesAndPermissionsRepository for MacroDB {
    #[tracing::instrument(skip(self), err)]
    async fn get_user_roles(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<RoleId>, UserRolesAndPermissionsError> {
        let user_roles: Vec<RoleId> = sqlx::query!(
            r#"
            SELECT
                ru."roleId" as role_id
            FROM "RolesOnUsers" ru
            WHERE ru."userId" = $1
            "#,
            user_id.as_ref()
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sqlx_error)?
        .iter()
        .filter_map(|r| {
            r.role_id.parse().ok().or_else(|| {
                tracing::warn!(role_id = %r.role_id, "Unknown role_id in database, skipping");
                None
            })
        })
        .collect();

        Ok(user_roles.into_iter().collect::<HashSet<_>>())
    }

    async fn get_user_permissions(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<Permission>, UserRolesAndPermissionsError> {
        self.get_user_permissions(user_id).await
    }

    async fn add_roles_to_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        role_ids: &[RoleId],
    ) -> Result<(), UserRolesAndPermissionsError> {
        self.add_roles_to_user(user_id, role_ids).await
    }

    async fn remove_roles_from_user(
        &self,
        user_id: &MacroUserIdStr<'_>,
        role_ids: &[RoleId],
    ) -> Result<(), UserRolesAndPermissionsError> {
        self.remove_roles_from_user(user_id, role_ids).await
    }
}
