//! Exercise the real read ports while a writer commits between table reads.

use super::*;
use rstest::rstest;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
enum ReadModel {
    Catalogue,
    Descriptors,
}

impl ReadModel {
    async fn read(self, catalogue: DieselCatalogueRepository, descriptors: DieselDescriptorRepository) -> Result<(usize, String), String> {
        match self {
            Self::Catalogue => {
                let snapshot = catalogue.explore_snapshot().await.map_err(|e| e.to_string())?;
                let row = snapshot.collections.first().ok_or("missing seeded collection")?;
                Ok((snapshot.categories.len(), row.slug().to_owned()))
            }
            Self::Descriptors => {
                let snapshot = descriptors.descriptor_snapshot().await.map_err(|e| e.to_string())?;
                let row = snapshot.safety_toggles.first().ok_or("missing seeded toggle")?;
                Ok((snapshot.tags.len(), row.slug().to_owned()))
            }
        }
    }
}

// The first view exposes the effective isolation through the seeded row count.
// Block the second read and commit an update to the third table. A transaction
// taking a new snapshot for each statement would return the updated slug.
#[rstest]
#[case(ReadModel::Catalogue, "weekend-favourites")]
#[case(ReadModel::Descriptors, "well-lit")]
fn consistent_snapshot(world: SharedContext, #[case] model: ReadModel, #[case] original: &str) -> Result<(), Box<dyn std::error::Error>> {
    a_diesel_backed_catalogue_and_descriptor_read_repository(world.clone());
    catalogue_and_descriptor_data_is_seeded_via_ingestion(world.clone());
    let mut ctx = world.lock().map_err(|_| "context lock poisoned")?;
    let handle = ctx.runtime.handle().clone();
    let read = || model.read(ctx.catalogue_repo.clone(), ctx.descriptor_repo.clone());
    let pending = read();
    let fresh = read();
    ctx.client.batch_execute(include_str!("snapshot_isolation.sql"))?;
    let mut writer = ctx.client.transaction()?;
    writer.batch_execute("LOCK TABLE themes, badges IN ACCESS EXCLUSIVE MODE")?;
    let reader = handle.spawn(pending);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let waiting: bool = writer.query_one(
            "SELECT EXISTS (SELECT FROM pg_locks WHERE NOT granted AND relation IN
             ('themes'::regclass, 'badges'::regclass) AND pg_backend_pid() = ANY(pg_blocking_pids(pid)))",
            &[],
        )?.get(0);
        if waiting {
            break;
        }
        if reader.is_finished() || Instant::now() >= deadline {
            return Err("reader did not reach the second table before the deadline".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    writer.batch_execute("UPDATE route_collections SET slug = 'updated'; UPDATE safety_toggles SET slug = 'updated'")?;
    writer.commit()?;
    let (visible, slug) = handle.block_on(reader)??;
    assert_eq!(visible, 1, "{model:?} must use repeatable read inside the transaction");
    assert_eq!(slug, original, "{model:?} must retain the pre-commit snapshot");
    let (_, current) = handle.block_on(fresh)?;
    assert_eq!(current, "updated", "the next {model:?} snapshot must see the commit");
    Ok(())
}
