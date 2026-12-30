//! Scenario-world methods for Overpass enrichment BDD tests.

use backend::test_support::postgres::shared_cluster_handle;
use color_eyre::eyre::{Result, WrapErr, eyre};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::support::embedded_postgres::provision_template_database;
use crate::{
    DatabaseHandle, ImmediateSleeper, MutableClock, NoJitter, OverpassEnrichmentWorld,
    RecordingEnrichmentMetrics, RuntimeHandle, ScriptedOverpassSource, launch_a_bounding_box,
};
use backend::domain::ports::{
    EnrichmentPoi, EnrichmentRequest, EnrichmentResponse, EnrichmentSourceError,
};
use backend::domain::{
    OverpassEnrichmentWorker, OverpassEnrichmentWorkerConfig, OverpassEnrichmentWorkerPorts,
    OverpassEnrichmentWorkerRuntime,
};
use backend::outbound::persistence::{
    DbPool, DieselEnrichmentProvenanceRepository, DieselOsmPoiRepository, PoolConfig,
};
use chrono::{TimeZone, Utc};
use postgres::NoTls;
use tokio::runtime::Runtime;
use uuid::Uuid;

enum CountTable {
    Pois,
    OverpassEnrichmentProvenance,
}

impl OverpassEnrichmentWorld {
    /// Build and wire a worker instance for one scenario.
    pub fn setup_worker(
        &self,
        config: OverpassEnrichmentWorkerConfig,
        source_data: Vec<Result<EnrichmentResponse, EnrichmentSourceError>>,
    ) -> Result<()> {
        let runtime = Runtime::new().wrap_err("create scenario runtime")?;

        let cluster = shared_cluster_handle().wrap_err("acquire shared test cluster")?;
        let temp_db = provision_template_database(cluster)
            .wrap_err("provision scenario template database")?;

        let database_url = temp_db.url().to_string();
        let pool = runtime
            .block_on(DbPool::new(PoolConfig::new(&database_url)))
            .wrap_err("create scenario database pool")?;

        let source = Arc::new(ScriptedOverpassSource::new(source_data));
        let metrics = Arc::new(RecordingEnrichmentMetrics::default());
        let clock = Arc::new(MutableClock::new(
            Utc.with_ymd_and_hms(2026, 2, 26, 12, 0, 0)
                .single()
                .ok_or_else(|| eyre!("fixed scenario time must be valid"))?,
        ));
        let worker = Arc::new(OverpassEnrichmentWorker::with_runtime(
            OverpassEnrichmentWorkerPorts::new(
                source.clone(),
                Arc::new(DieselOsmPoiRepository::new(pool.clone())),
                Arc::new(DieselEnrichmentProvenanceRepository::new(pool)),
                metrics.clone(),
            ),
            clock.clone(),
            OverpassEnrichmentWorkerRuntime {
                sleeper: Arc::new(ImmediateSleeper),
                jitter: Arc::new(NoJitter),
            },
            config,
        ));

        self.runtime.set(RuntimeHandle(Arc::new(runtime)));
        self.worker.set(worker);
        self.database_url.set(database_url);
        self.source.set(source);
        self.metrics.set(metrics);
        self.clock.set(clock);
        self._database.set(DatabaseHandle(Arc::new(temp_db)));
        Ok(())
    }

    /// Start from default config, apply a mutation closure, and set up a worker.
    pub fn setup_with_config_and_data(
        &self,
        configure: impl FnOnce(&mut OverpassEnrichmentWorkerConfig),
        source_data: Vec<Result<EnrichmentResponse, EnrichmentSourceError>>,
    ) -> Result<()> {
        let mut config = self.default_config();
        configure(&mut config);
        self.setup_worker(config, source_data)
    }

    /// Return the default worker configuration used by BDD scenarios.
    pub fn default_config(&self) -> OverpassEnrichmentWorkerConfig {
        OverpassEnrichmentWorkerConfig {
            max_concurrent_calls: 2,
            max_daily_requests: 10_000,
            max_daily_transfer_bytes: 1_073_741_824,
            max_attempts: 1,
            initial_backoff: std::time::Duration::from_millis(50),
            max_backoff: std::time::Duration::from_millis(250),
            circuit_failure_threshold: 3,
            circuit_open_cooldown: std::time::Duration::from_secs(60),
        }
    }

    /// Create a deterministic synthetic source response payload.
    pub fn make_response(&self, poi_count: usize, transfer_bytes: u64) -> EnrichmentResponse {
        EnrichmentResponse {
            transfer_bytes,
            source_url: "https://overpass.example/api/interpreter".to_owned(),
            pois: (0..poi_count)
                .map(|idx| EnrichmentPoi {
                    element_type: "node".to_owned(),
                    element_id: idx as i64,
                    longitude: -3.20 + idx as f64 * 0.01,
                    latitude: 55.95,
                    tags: BTreeMap::from([("name".to_owned(), format!("BDD POI {idx}"))]),
                })
                .collect(),
        }
    }

    /// Run an operation with runtime, worker, and database URL handles.
    pub fn execute_async<T>(
        &self,
        operation: impl FnOnce(&Runtime, &Arc<OverpassEnrichmentWorker>, &str) -> T,
    ) -> Result<T> {
        let runtime = self
            .runtime
            .get()
            .ok_or_else(|| eyre!("runtime should be set"))?;
        let worker = self
            .worker
            .get()
            .ok_or_else(|| eyre!("worker should be set"))?;
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database URL should be set"))?;
        Ok(operation(&runtime.0, &worker, database_url.as_str()))
    }

    /// Execute one enrichment job for the Launch-A bounds fixture.
    pub fn run_job(&self) -> Result<()> {
        let result = self.execute_async(|runtime, worker, _database_url| {
            runtime.block_on(async {
                let request = EnrichmentRequest {
                    job_id: Uuid::new_v4(),
                    bounding_box: launch_a_bounding_box(),
                    tags: vec!["amenity".to_owned()],
                };
                worker.process_job(request).await
            })
        })?;
        self.last_result.set(result);
        Ok(())
    }

    /// Generic helper for querying the row count of a single table.
    fn query_table_count(&self, table: CountTable) -> Result<i64> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database URL should be set"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;
        let query = match table {
            CountTable::Pois => "SELECT COUNT(*) FROM pois",
            CountTable::OverpassEnrichmentProvenance => {
                "SELECT COUNT(*) FROM overpass_enrichment_provenance"
            }
        };
        Ok(client.query_one(query, &[])?.get::<_, i64>(0))
    }

    /// Query the persisted POI count from the scenario database.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// world.run_job().expect("run enrichment job");
    ///
    /// assert_eq!(world.query_poi_count().expect("query POIs"), 2, "expected two POIs");
    /// ```
    pub fn query_poi_count(&self) -> Result<i64> {
        self.query_table_count(CountTable::Pois)
    }

    /// Query the persisted enrichment provenance row count.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// world.run_job().expect("run enrichment job");
    ///
    /// assert_eq!(world.query_provenance_count().expect("query provenance"), 1, "expected one record");
    /// ```
    pub fn query_provenance_count(&self) -> Result<i64> {
        self.query_table_count(CountTable::OverpassEnrichmentProvenance)
    }

    /// Query the latest persisted enrichment provenance row.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// world.run_job().expect("run enrichment job");
    ///
    /// let latest = world
    ///     .query_latest_provenance()
    ///     .expect("query provenance")
    ///     .expect("one provenance row");
    ///
    /// assert_eq!(latest.0, "https://overpass.example/api/interpreter");
    /// assert_eq!(latest.1, "2026-02-26T12:00:00Z");
    /// ```
    pub fn query_latest_provenance(&self) -> Result<Option<(String, String, [f64; 4])>> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database URL should be set"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;

        let row = client.query_opt(
            concat!(
                "SELECT source_url, ",
                "to_char(imported_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), ",
                "bounds_min_lng, bounds_min_lat, ",
                "bounds_max_lng, bounds_max_lat ",
                "FROM overpass_enrichment_provenance ",
                "ORDER BY imported_at DESC, id DESC ",
                "LIMIT 1"
            ),
            &[],
        )?;

        Ok(row.map(|row| {
            let source_url = row.get::<_, String>(0);
            let imported_at = row.get::<_, String>(1);
            let bounding_box = [
                row.get::<_, f64>(2),
                row.get::<_, f64>(3),
                row.get::<_, f64>(4),
                row.get::<_, f64>(5),
            ];
            (source_url, imported_at, bounding_box)
        }))
    }

    /// Drop the provenance table to force persistence failures.
    ///
    /// # Examples
    ///
    /// ```ignore
    /// world.drop_provenance_table().expect("drop provenance table");
    /// world.run_job().expect("run enrichment job");
    /// // A subsequent job now fails during provenance persistence.
    /// ```
    pub fn drop_provenance_table(&self) -> Result<()> {
        let database_url = self
            .database_url
            .get()
            .ok_or_else(|| eyre!("database URL should be set"))?;
        let mut client = postgres::Client::connect(database_url.as_str(), NoTls)
            .wrap_err("connect to scenario database")?;
        client.batch_execute("DROP TABLE IF EXISTS overpass_enrichment_provenance")?;
        Ok(())
    }

    /// Advance the fixture clock by the provided number of seconds.
    pub fn advance_clock_seconds(&self, seconds: i64) -> Result<()> {
        let clock = self
            .clock
            .get()
            .ok_or_else(|| eyre!("clock should be set"))?;
        clock.advance_seconds(seconds);
        Ok(())
    }
}
