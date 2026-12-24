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

use std::sync::Arc;

use ymir_data::repo::sea_orm::Executor;

use crate::data::repo_traits::connector_distro_relation_repo::ConnectorDistroRelationRepoTrait;
use crate::data::repo_traits::connector_instance_repo::ConnectorInstanceRepoTrait;
use crate::data::repo_traits::connector_template_repo::ConnectorTemplateRepoTrait;
use crate::data::repo_traits::connector_use_repo::ConnectorUseRepoTrait;

#[mockall::automock]
pub trait ConnectorRepoTrait: Send + Sync {
    fn get_templates_repo(&self) -> Arc<dyn ConnectorTemplateRepoTrait>;
    fn get_instances_repo(&self) -> Arc<dyn ConnectorInstanceRepoTrait>;
    fn get_distro_relation_repo(&self) -> Arc<dyn ConnectorDistroRelationRepoTrait>;
    fn get_uses_repo(&self) -> Arc<dyn ConnectorUseRepoTrait>;
    fn scoped(&self, exec: &Executor) -> Arc<dyn ConnectorRepoTrait>;
}
