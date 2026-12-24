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


//! How a service keeps the context that keeps the service.

use std::sync::{Arc, Weak};

/// Strong on the long-lived root context, weak on transaction-scoped clones so the transaction
/// drops with them.
pub enum CtxRef<T> {
    Root(Arc<T>),
    Scoped(Weak<T>),
}

impl<T> CtxRef<T> {
    pub fn upgrade(&self) -> Arc<T> {
        match self {
            Self::Root(ctx) => ctx.clone(),
            Self::Scoped(weak) => weak
                .upgrade()
                .expect("scoped AppContext is alive while its services execute"),
        }
    }
}

impl<T> Clone for CtxRef<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Root(ctx) => Self::Root(ctx.clone()),
            Self::Scoped(weak) => Self::Scoped(weak.clone()),
        }
    }
}
