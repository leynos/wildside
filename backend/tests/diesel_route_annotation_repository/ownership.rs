//! Exercise the annotations command against the real PostgreSQL ownership data.

use std::sync::Arc;

use backend::domain::ports::{
    FixtureIdempotencyRepository, RouteAnnotationRepository, RouteAnnotationsCommand,
    UpsertNoteRequest,
};
use backend::domain::{ErrorCode, RouteAnnotationsService, RouteNote, RouteNoteContent, UserId};
use rstest::rstest;
use uuid::Uuid;

use super::{TestContext, repo_context, seed_user_and_route};

#[rstest]
#[case::create(None)]
#[case::update(Some(1))]
fn only_the_route_owner_can_upsert_notes(
    repo_context: TestContext,
    #[case] expected_revision: Option<u32>,
) -> Result<(), Box<dyn std::error::Error>> {
    let TestContext {
        runtime,
        repository,
        user_id,
        route_id,
        _database: database,
    } = repo_context;
    let other = UserId::random();
    seed_user_and_route(&database.url().to_string(), &other, Uuid::new_v4())?;
    let service = RouteAnnotationsService::new(
        Arc::new(repository.clone()),
        Arc::new(FixtureIdempotencyRepository),
    );
    runtime.block_on(async {
        for author in [&other, &user_id] {
            let note_id = Uuid::new_v4();
            if expected_revision.is_some() {
                // A legacy note can belong to its author even on someone else's route.
                let note = RouteNote::new(
                    note_id,
                    route_id,
                    author.clone(),
                    RouteNoteContent::new("before"),
                );
                repository.save_note(&note, None).await?;
            }
            let result = service
                .upsert_note(UpsertNoteRequest {
                    note_id,
                    route_id,
                    poi_id: None,
                    user_id: author.clone(),
                    body: "after".to_owned(),
                    expected_revision,
                    idempotency_key: None,
                })
                .await;
            let stored = repository.find_note_by_id(&note_id).await?;
            if author == &other {
                let error = result.expect_err("a foreign route must reject the note");
                assert_eq!(
                    error.code(),
                    ErrorCode::NotFound,
                    "foreign routes must appear absent"
                );
                assert_eq!(
                    stored.as_ref().map(|note| note.body.as_str()),
                    expected_revision.map(|_| "before"),
                    "denied writes must leave storage unchanged"
                );
            } else {
                let response = result.expect("the route owner may write");
                assert_eq!(
                    response.note.revision,
                    expected_revision.unwrap_or_default() + 1,
                    "the owner's write must advance the revision"
                );
                assert_eq!(
                    stored.as_ref().map(|note| note.body.as_str()),
                    Some("after"),
                    "the owner's edit must persist"
                );
            }
        }
        Ok(())
    })
}

#[rstest]
fn progress_updates_require_the_route_owner(
    repo_context: TestContext,
) -> Result<(), Box<dyn std::error::Error>> {
    use backend::domain::ports::UpdateProgressRequest;

    let TestContext {
        runtime,
        repository,
        user_id,
        route_id,
        _database: database,
    } = repo_context;
    let other = UserId::random();
    seed_user_and_route(&database.url().to_string(), &other, Uuid::new_v4())?;
    let service = RouteAnnotationsService::new(
        Arc::new(repository.clone()),
        Arc::new(FixtureIdempotencyRepository),
    );
    runtime.block_on(async {
        let request = UpdateProgressRequest {
            route_id,
            user_id: other.clone(),
            visited_stop_ids: vec![Uuid::new_v4()],
            expected_revision: None,
            idempotency_key: None,
        };
        let error = service
            .update_progress(request.clone())
            .await
            .expect_err("foreign route");
        assert_eq!(
            error.code(),
            ErrorCode::NotFound,
            "foreign routes must appear absent"
        );
        assert!(
            repository.find_progress(&route_id, &other).await?.is_none(),
            "a rejected update must leave no progress"
        );
        let result = service
            .update_progress(UpdateProgressRequest {
                user_id: user_id.clone(),
                ..request
            })
            .await
            .expect("the owner may save progress");
        let stored = repository
            .find_progress(&route_id, &user_id)
            .await?
            .expect("durable progress");
        assert_eq!(
            stored.visited_stop_ids, result.progress.visited_stop_ids,
            "the owner's visited stops must persist"
        );
        Ok(())
    })
}
