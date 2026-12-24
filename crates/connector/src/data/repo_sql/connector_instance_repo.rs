/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter, RuntimeErr, SqlErr, SqlxError};
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::{Executor, OwnerScopeExt};
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::entities::connector_instances;
use crate::data::entities::connector_instances::NewConnectorInstanceModel;
use crate::data::repo_traits::connector_instance_repo::ConnectorInstanceRepoTrait;
use crate::data::repo_traits::connector_repo_errors::{
    ConnectorAgentRepoErrors, ConnectorInstanceRepoErrors,
};

pub struct ConnectorInstanceRepoForSql {
    db_connection: Executor,
}

impl ConnectorInstanceRepoForSql {
    pub fn new(db_connection: impl Into<Executor>) -> Self {
        Self {
            db_connection: db_connection.into(),
        }
    }
}

#[async_trait::async_trait]
impl ConnectorInstanceRepoTrait for ConnectorInstanceRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn create_instance(
        &self,
        new_instance_model: &NewConnectorInstanceModel,
    ) -> Outcome<connector_instances::Model> {
        let model: connector_instances::ActiveModel = new_instance_model.clone().into();
        let instance = connector_instances::Entity::insert(model)
            .exec_with_returning(&self.db_connection)
            .await;

        match instance {
            Ok(instance) => Ok(instance),
            Err(err) => match err {
                DbErr::Query(RuntimeErr::SqlxError(SqlxError::Database(ref db_err)))
                | DbErr::Exec(RuntimeErr::SqlxError(SqlxError::Database(ref db_err))) => {
                    if let Some(code) = db_err.code() {
                        if code == "23505"
                            && db_err
                                .message()
                                .contains("idx_unique_distribution_connector")
                        {
                            Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                                ConnectorInstanceRepoErrors::ErrorCreatingTemplateByDuplication(
                                    err.to_string(),
                                ),
                            )
                            .into_errors())
                        } else {
                            Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                                ConnectorInstanceRepoErrors::ErrorCreatingInstance(err.to_string()),
                            )
                            .into_errors())
                        }
                    } else {
                        Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                            ConnectorInstanceRepoErrors::ErrorCreatingInstance(err.to_string()),
                        )
                        .into_errors())
                    }
                }
                _ => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                    ConnectorInstanceRepoErrors::ErrorCreatingInstance(err.to_string()),
                )
                .into_errors()),
            },
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_instance_by_id(
        &self,
        scope: &OwnerScope,
        instance_id: &str,
    ) -> Outcome<Option<connector_instances::Model>> {
        let result = connector_instances::Entity::find_by_id(instance_id)
            .filter(scope.condition(
                connector_instances::Column::UserId,
                connector_instances::Column::UserRole,
                connector_instances::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;
        match result {
            Ok(opt) => Ok(opt),
            Err(err) => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                ConnectorInstanceRepoErrors::ErrorFetchingInstance(err.to_string()),
            )
            .into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_instance_by_name_and_version(
        &self,
        scope: &OwnerScope,
        name: &str,
        version: &str,
    ) -> Outcome<Option<connector_instances::Model>> {
        let result = connector_instances::Entity::find()
            .filter(connector_instances::Column::TemplateName.eq(name))
            .filter(connector_instances::Column::TemplateVersion.eq(version))
            .filter(scope.condition(
                connector_instances::Column::UserId,
                connector_instances::Column::UserRole,
                connector_instances::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;
        match result {
            Ok(opt) => Ok(opt),
            Err(err) => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                ConnectorInstanceRepoErrors::ErrorFetchingInstance(err.to_string()),
            )
            .into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_instances_by_distribution(
        &self,
        scope: &OwnerScope,
        distribution_id: &str,
    ) -> Outcome<Option<connector_instances::Model>> {
        let result = connector_instances::Entity::find()
            .filter(connector_instances::Column::DistributionId.eq(distribution_id))
            .filter(scope.condition(
                connector_instances::Column::UserId,
                connector_instances::Column::UserRole,
                connector_instances::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;
        match result {
            Ok(list) => Ok(list),
            Err(err) => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                ConnectorInstanceRepoErrors::ErrorFetchingInstance(err.to_string()),
            )
            .into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_instance_by_name_and_version(
        &self,
        scope: &OwnerScope,
        name: &str,
        version: &str,
    ) -> Outcome<()> {
        let result = connector_instances::Entity::delete_many()
            .filter(connector_instances::Column::TemplateName.eq(name))
            .filter(connector_instances::Column::TemplateVersion.eq(version))
            .filter(scope.condition(
                connector_instances::Column::UserId,
                connector_instances::Column::UserRole,
                connector_instances::Column::Visibility,
            ))
            .exec(&self.db_connection)
            .await;

        match result {
            Ok(delete_result) => match delete_result.rows_affected {
                0 => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                    ConnectorInstanceRepoErrors::InstanceNotFound,
                )
                .into_errors()),
                _ => Ok(()),
            },
            Err(err) => Err(ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                ConnectorInstanceRepoErrors::ErrorDeletingInstance(err.to_string()),
            )
            .into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_instance_by_id(&self, scope: &OwnerScope, instance_id: &str) -> Outcome<Owner> {
        let deleted = connector_instances::Entity::delete_many()
            .filter(connector_instances::Column::Id.eq(instance_id))
            .filter(scope.condition(
                connector_instances::Column::UserId,
                connector_instances::Column::UserRole,
                connector_instances::Column::Visibility,
            ))
            .exec_with_returning(&self.db_connection)
            .await
            .map_err(|err| {
                // A transfer that started using it meanwhile.
                let why = match err.sql_err() {
                    Some(SqlErr::ForeignKeyConstraintViolation(_)) => {
                        ConnectorInstanceRepoErrors::InstanceInUse(instance_id.to_string())
                    }
                    _ => ConnectorInstanceRepoErrors::ErrorDeletingInstance(err.to_string()),
                };
                ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(why).into_errors()
            })?;
        deleted
            .into_iter()
            .next()
            .map(|instance| instance.owner())
            .ok_or_else(|| {
                ConnectorAgentRepoErrors::ConnectorInstanceRepoErrors(
                    ConnectorInstanceRepoErrors::InstanceNotFound,
                )
                .into_errors()
            })
    }
}
