//! Scenario-world methods for OSM ingestion BDD tests.

use backend::test_support::postgres::shared_cluster_handle;
use color_eyre::eyre::{Result, WrapErr, eyre};
use std::path::Path;
use std::sync::Arc;

use crate::support::embedded_postgres::provision_template_database;
use crate::support::table_helpers::drop_table;
use crate::{
    DatabaseHandle, FixtureOsmSource, GEOFENCE_BOUNDS, INPUT_DIGEST, OsmIngestionWorld,
    RuntimeHandle, SOURCE_URL,
};
use backend::domain::OsmIngestionCommandService;
use backend::domain::ports::{OsmIngestionCommand, OsmIngestionRequest};
use backend::outbound::persistence::{DbPool, DieselOsmIngestionProvenanceRepository, PoolConfig};
use mockable::DefaultClock;
use postgres::NoTls;
use tokio::runtime::Runtime;

impl OsmIngestionWorld {
    pub fn setup_command(&self) -> Result<()> {
        let runtime = Runtime::new().wrap_err("create scenario runtime")?;

        let cluster = shared_cluster_handle().wrap_err("acquire shared test cluster")?;
        let temp_db = provision_template_database(cluster)
            .wrap_err("provision scenario template database")?;

        let database_url = temp_db.url().to_string();
        let pool = runtime
            .block_on(DbPool::new(PoolConfig::new(&database_url)))
            .wrap_err("create scenario database pool")?;

        let command = OsmIngestionCommandService::new(
            Arc::new(FixtureOsmSource),
            Arc::new(DieselOsmIngestionProvenanceRepository::new(pool.clone())),
            Arc::new(DefaultClock),
        );

        self.runtime.set(RuntimeHandle(Arc::new(runtime)));
        self.command.set(command);
        self.database_url.set(database_url);
        self._database.set(DatabaseHandle(Arc::new(temp_db)));
        Ok(())
    }

    pub fn execute_async<T>(
        &self,
        operation: impl FnOnce(
            &Runtime,
            &OsmIngestionCommandService<FixtureOsmSource, DieselOsmIngestionProvenanceRepository>,
            &str,
        ) -> T,
    ) -> Result<T> {
        let runtime = self.runtime.get().ok_or_else(|| eyre!("runtime"))?;
        let command = self.command.get().ok_or_else(|| eyre!("command"))?;
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database url"))?;
        Ok(operation(&runtime.0, &command, database_url.as_str()))
    }

    pub fn run_ingest(&self, geofence_id: &str) -> Result<()> {
        let geofence_id = geofence_id.to_owned();
        let result = self.execute_async(|runtime, command, _database_url| {
            runtime.block_on(async {
                let request = OsmIngestionRequest {
                    osm_pbf_path: Path::new("fixtures/launch.osm.pbf").to_path_buf(),
                    source_url: SOURCE_URL.to_owned(),
                    geofence_id,
                    geofence_bounds: GEOFENCE_BOUNDS,
                    input_digest: INPUT_DIGEST.to_owned(),
                };
                command.ingest(request).await
            })
        })?;
        self.last_result.set(result);
        Ok(())
    }

    pub fn query_counts(&self) -> Result<(i64, i64)> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database url"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;
        let poi_count = client
            .query_one("SELECT COUNT(*) FROM pois", &[])?
            .get::<_, i64>(0);
        let has_provenance_table = client
            .query_one(
                "SELECT to_regclass('osm_ingestion_provenance') IS NOT NULL",
                &[],
            )?
            .get::<_, bool>(0);
        let provenance_count = if has_provenance_table {
            client
                .query_one("SELECT COUNT(*) FROM osm_ingestion_provenance", &[])?
                .get::<_, i64>(0)
        } else {
            0
        };
        Ok((poi_count, provenance_count))
    }

    pub fn query_poi_count(&self) -> Result<i64> {
        Ok(self.query_counts()?.0)
    }

    pub fn assert_provenance_row(&self) -> Result<()> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database url"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;
        let row = client
            .query_one(
                "SELECT source_url, input_digest, bounds_min_lng, bounds_min_lat, bounds_max_lng, bounds_max_lat \
                 FROM osm_ingestion_provenance LIMIT 1",
                &[],
            )
            ?;
        let source_url: String = row.get(0);
        let input_digest: String = row.get(1);
        let bounds = [
            row.get::<_, f64>(2),
            row.get::<_, f64>(3),
            row.get::<_, f64>(4),
            row.get::<_, f64>(5),
        ];
        assert_eq!(source_url, SOURCE_URL);
        assert_eq!(input_digest, INPUT_DIGEST);
        assert_eq!(bounds, GEOFENCE_BOUNDS);
        Ok(())
    }

    pub fn assert_poi_rows(&self) -> Result<()> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database url"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;
        let rows = client.query(
            "SELECT element_type, id, (location)[0], (location)[1], osm_tags->>'name' \
                 FROM pois ORDER BY id",
            &[],
        )?;

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get::<_, String>(0), "node");
        assert_eq!(rows[0].get::<_, i64>(1), 100);
        assert_eq!(rows[0].get::<_, f64>(2), -3.20);
        assert_eq!(rows[0].get::<_, f64>(3), 55.95);
        assert_eq!(rows[0].get::<_, String>(4), "Fixture POI");
        assert_eq!(rows[1].get::<_, String>(0), "way");
        assert_eq!(rows[1].get::<_, i64>(1), 200);
        assert_eq!(rows[1].get::<_, f64>(2), -3.19);
        assert_eq!(rows[1].get::<_, f64>(3), 55.96);
        assert_eq!(rows[1].get::<_, String>(4), "Fixture POI");
        Ok(())
    }

    pub fn drop_provenance_table(&self) -> Result<()> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database url"))?;
        drop_table(database_url.as_str(), "osm_ingestion_provenance")
            .map_err(|error| eyre!(error))?;
        Ok(())
    }
}
