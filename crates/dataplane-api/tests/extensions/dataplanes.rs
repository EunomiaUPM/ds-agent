//! Two data planes serving `http-pull` with the same labels: freezing must refuse them.

use common::extensions::{ExtensionContext, ExtensionsConfig, FindingCode, Freezer};
use dataplane_api::dataplane;
use dataplane_api::entities::DataAddressDto;
use dataplane_api::extensions::DataPlanes;
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use ymir_core::errors::Outcome;

#[derive(Default)]
struct Quiet;

impl Quiet {
    fn none() -> Outcome<Option<DataAddressDto>> {
        Ok(None)
    }
}

/// A test data plane for HTTP pull.
#[dataplane("test-a", profiles = [HTTP_PULL], labels = ["eu"])]
impl DataPlaneFacadeTrait for Quiet {
    async fn on_transfer_request_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_request_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_start_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_start_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_suspension_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_suspension_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_completion_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_completion_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_termination_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_termination_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
}

#[derive(Default)]
struct Other;

/// Another one for HTTP pull, with the same label.
#[dataplane("test-b", profiles = [HTTP_PULL, HTTP_PUSH], labels = ["eu"], enforces_data_access)]
impl DataPlaneFacadeTrait for Other {
    async fn on_transfer_request_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_request_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_start_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_start_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_suspension_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_suspension_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_completion_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_completion_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_termination_pre(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
    async fn on_transfer_termination_post(
        &self,
        _: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Quiet::none()
    }
}

/// Two data planes on one profile and the same labels stop the boot.
#[test]
fn one_profile_with_the_same_labels_is_ambiguous() {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let planes = DataPlanes::freeze(&mut freezer);
    let findings = freezer.finish().unwrap_err();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].code, FindingCode::DataplaneAmbiguous);
    assert!(findings[0].message.contains("http-pull"));
    drop(planes);
}

/// The tag puts what it declares in the catalogue and builds a default piece.
#[test]
fn the_tag_declares_profiles_labels_and_enforcement() {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let planes = DataPlanes::freeze(&mut freezer)
        .build(std::sync::Arc::new(()))
        .unwrap();
    let b = planes.iter().find(|p| p.id == "test-b").unwrap();
    assert!(b.spec.enforces_data_access);
    assert_eq!(b.spec.labels, ["eu"]);
    assert_eq!(b.spec.profiles.len(), 2);
}
