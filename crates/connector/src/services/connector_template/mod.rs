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

//! Connector template use cases: CRUD over reusable, parameterised blueprints.

pub mod service;

use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_data::paginated_spec::{Page, Paginated, Sort};

use crate::entities::filters::ConnectorTemplateFilter;
use connector_api::entities::connector_template::ConnectorTemplateDto;

/// Service interface for connector template CRUD operations.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorTemplateServiceTrait: Send + Sync {
    /// Page of templates matching the filters.
    async fn get_all_templates(
        &self,
        user: &UserInfo,
        filters: &ConnectorTemplateFilter,
        page: &Page,
        sort: Sort,
    ) -> Outcome<Paginated<ConnectorTemplateDto>>;
    /// Every version of the template named `template_id`.
    async fn get_templates_by_id(
        &self,
        user: &UserInfo,
        template_id: &str,
    ) -> Outcome<Vec<ConnectorTemplateDto>>;
    async fn get_template_by_name_and_version(
        &self,
        user: &UserInfo,
        name: &str,
        version: &str,
    ) -> Outcome<Option<ConnectorTemplateDto>>;
    /// Checks that every placeholder is declared, then stores the template as the caller's.
    async fn create_template(
        &self,
        user: &UserInfo,
        new_template: &mut ConnectorTemplateDto,
    ) -> Outcome<ConnectorTemplateDto>;
    async fn delete_template_by_name_and_version(
        &self,
        user: &UserInfo,
        name: &str,
        version: &str,
    ) -> Outcome<()>;
}
