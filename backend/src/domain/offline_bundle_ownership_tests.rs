//! Verify that offline manifest updates check route access before persistence.

use super::*;

#[rstest]
#[tokio::test]
async fn reject_bundle_for_another_users_route() -> TestResult {
    let bundle = sample_bundle_payload()?;
    let user_id = resolve_owner_user_id(&bundle)?;
    let mut repo = MockOfflineBundleRepository::new();
    repo.expect_owns_route()
        .with(
            mockall::predicate::eq(bundle.route_id.expect("route fixture")),
            mockall::predicate::eq(user_id.clone()),
        )
        .once()
        .return_once(|_, _| Ok(false));
    repo.expect_save().never();
    let error = make_service(repo)
        .upsert_bundle(UpsertOfflineBundleRequest {
            user_id,
            bundle,
            idempotency_key: None,
        })
        .await
        .expect_err("the manifest must reference an owned route");
    assert_eq!(
        error.code(),
        crate::domain::ErrorCode::NotFound,
        "foreign routes must appear absent"
    );
    Ok(())
}
