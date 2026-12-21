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

//! Factory port allowing [`PolicyGroupStoreTrait`] to join transactional units of work.

use std::sync::Arc;

use policy_api::services::group_store::PolicyGroupStoreTrait;
use ymir_data::repo::sea_orm::Executor;

/// Produces [`PolicyGroupStoreTrait`] instances bound to the root pool or a transaction [`Executor`].
pub trait PolicyStoreFactoryTrait: Send + Sync {
    /// Returns a group store bound to this factory's current executor.
    fn group_store(&self) -> Arc<dyn PolicyGroupStoreTrait>;
    /// Clones this factory over `exec` so writes participate in an enclosing `UnitOfWork`.
    fn scoped(&self, exec: &Executor) -> Arc<dyn PolicyStoreFactoryTrait>;
}
