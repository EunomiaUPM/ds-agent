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

//! A left operand measured by a gRPC service: only the declared context parts are sent, answers
//! are cached for the TTL it declared, and any failure is unknown, which denies.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::{DateTime, TimeDelta, Utc};
use policy_spi::entities::{ContextPart, EvalContext, Value, ValueKind};
use policy_spi::extensions::LeftOperandTrait;
use tonic::transport::Channel;
use ymir_core::errors::{Errors, Outcome};

use crate::remote::grpc::proto::policy_extension_client::PolicyExtensionClient;
use crate::remote::grpc::proto::{measure_reply, typed_value, MeasureRequest, TypedValue};

pub struct GrpcLeftOperand {
    key: String,
    kind: ValueKind,
    needs: &'static [ContextPart],
    timeout: Duration,
    ttl: Duration,
    client: PolicyExtensionClient<Channel>,
    /// Answers by the context sent, while their TTL lasts.
    cache: Mutex<HashMap<String, (Instant, Value)>>,
    /// After a failed call the service is not asked again until then: a minimal breaker.
    down_until: Mutex<Option<Instant>>,
}

impl GrpcLeftOperand {
    const COOLDOWN: Duration = Duration::from_secs(5);

    pub fn new(
        key: String,
        kind: ValueKind,
        needs: &'static [ContextPart],
        timeout: Duration,
        ttl: Duration,
        client: PolicyExtensionClient<Channel>,
    ) -> Self {
        Self {
            key,
            kind,
            needs,
            timeout,
            ttl,
            client,
            cache: Mutex::new(HashMap::new()),
            down_until: Mutex::new(None),
        }
    }

    fn cached(&self, context: &str) -> Option<Value> {
        let cache = self.cache.lock().ok()?;
        let (at, value) = cache.get(context)?;
        (at.elapsed() < self.ttl).then(|| value.clone())
    }

    fn remember(&self, context: String, value: &Value) {
        if self.ttl.is_zero() {
            return;
        }
        if let Ok(mut cache) = self.cache.lock() {
            cache.retain(|_, (at, _)| at.elapsed() < self.ttl);
            cache.insert(context, (Instant::now(), value.clone()));
        }
    }

    fn is_down(&self) -> bool {
        self.down_until
            .lock()
            .ok()
            .and_then(|d| *d)
            .is_some_and(|until| Instant::now() < until)
    }

    fn mark_down(&self) {
        if let Ok(mut down) = self.down_until.lock() {
            *down = Some(Instant::now() + Self::COOLDOWN);
        }
    }

    /// The value the service sent, if it has the kind it declared.
    fn typed(&self, value: TypedValue) -> Outcome<Value> {
        let value = match value.value {
            Some(typed_value::Value::Number(n)) => Value::Number(n),
            Some(typed_value::Value::DateTime(raw)) => Value::DateTime(
                raw.parse::<DateTime<Utc>>()
                    .map_err(|e| self.unknown(&format!("bad date-time: {e}")))?,
            ),
            Some(typed_value::Value::DurationSeconds(s)) => Value::Duration(TimeDelta::seconds(s)),
            Some(typed_value::Value::Text(t)) => Value::Text(t),
            Some(typed_value::Value::Bool(b)) => Value::Bool(b),
            Some(typed_value::Value::Concept(c)) => Value::Concept(c),
            None => return Err(self.unknown("empty value")),
        };
        if value.kind() != Some(self.kind) {
            tracing::warn!(key = %self.key, "grpc extension answered with another kind");
            return Err(self.unknown("value of another kind than declared"));
        }
        Ok(value)
    }

    fn unknown(&self, why: &str) -> Errors {
        Errors::crazy(format!("{} is unknown: {why}", self.key))
    }
}

#[async_trait::async_trait]
impl LeftOperandTrait for GrpcLeftOperand {
    fn kind(&self) -> ValueKind {
        self.kind
    }

    fn needs(&self) -> &'static [ContextPart] {
        self.needs
    }

    async fn value(&self, cx: &EvalContext) -> Outcome<Value> {
        let context = cx.parts(self.needs).to_string();
        if let Some(value) = self.cached(&context) {
            return Ok(value);
        }
        if self.is_down() {
            return Err(self.unknown("the service failed recently"));
        }
        let request = MeasureRequest {
            key: self.key.clone(),
            context: context.clone(),
        };
        let mut client = self.client.clone();
        let reply = match tokio::time::timeout(self.timeout, client.measure(request)).await {
            Ok(Ok(reply)) => reply.into_inner(),
            Ok(Err(status)) => {
                self.mark_down();
                return Err(self.unknown(status.message()));
            }
            Err(_) => {
                self.mark_down();
                return Err(self.unknown("timed out"));
            }
        };
        match reply.result {
            Some(measure_reply::Result::Value(value)) => {
                let value = self.typed(value)?;
                self.remember(context, &value);
                Ok(value)
            }
            Some(measure_reply::Result::Unknown(why)) => Err(self.unknown(&why)),
            None => Err(self.unknown("empty reply")),
        }
    }
}
