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

//! Everything a piece receives when it is built; one type, so what a piece sees can be narrowed
//! later without touching every piece.

use std::any::{type_name, Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

use sea_orm::DatabaseConnection;
use serde::de::DeserializeOwned;
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::root_context::RootContext;

/// Services the composition hands to the pieces, by type.
type Services = HashMap<TypeId, Arc<dyn Any + Send + Sync>>;

/// What a piece gets at build time: the process infrastructure, the agent's config sections and
/// the services the composition hands over (the dataplane manager, for the native dataplane).
#[derive(Clone, Default)]
pub struct ExtensionContext {
    root: Option<Arc<RootContext>>,
    sections: Arc<Value>,
    services: Arc<Services>,
}

impl ExtensionContext {
    /// `sections` is the agent's config as JSON; pieces read their own section from it.
    pub fn new(root: Arc<RootContext>, sections: Value) -> Self {
        Self {
            root: Some(root),
            sections: Arc::new(sections),
            services: Arc::default(),
        }
    }

    /// The same context with `service` added; a later one of the same type wins.
    pub fn with_service<T: Send + Sync + 'static>(&self, service: Arc<T>) -> Self {
        let mut services = (*self.services).clone();
        services.insert(TypeId::of::<T>(), service);
        Self {
            root: self.root.clone(),
            sections: self.sections.clone(),
            services: Arc::new(services),
        }
    }

    /// The service of type `T` the composition handed over.
    pub fn service<T: Send + Sync + 'static>(&self) -> Outcome<Arc<T>> {
        self.services
            .get(&TypeId::of::<T>())
            .cloned()
            .and_then(|s| s.downcast::<T>().ok())
            .ok_or_else(|| {
                Errors::crazy(format!("no {} handed to the extensions", type_name::<T>()))
            })
    }

    /// No infrastructure: for tests and for pieces that need nothing.
    pub fn bare() -> Self {
        Self::default()
    }

    pub fn root(&self) -> Outcome<&RootContext> {
        self.root
            .as_deref()
            .ok_or_else(|| Errors::crazy("no root context when building this extension"))
    }

    pub fn db(&self) -> Outcome<&DatabaseConnection> {
        Ok(&self.root()?.db)
    }

    /// The config section `name`, read as `T`.
    pub fn section<T: DeserializeOwned>(&self, name: &str) -> Outcome<T> {
        let value = self
            .sections
            .get(name)
            .cloned()
            .ok_or_else(|| Errors::crazy(format!("no config section {name}")))?;
        serde_json::from_value(value)
            .map_err(|e| Errors::crazy(format!("config section {name}: {e}")))
    }
}
