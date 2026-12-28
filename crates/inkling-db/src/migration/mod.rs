use sea_orm_migration::prelude::*;

mod m20260101_000001_initial_schema;
mod m20260101_000002_fts5_search;
mod m20260101_000003_perf_indexes;

#[derive(Debug)]
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260101_000001_initial_schema::Migration),
            Box::new(m20260101_000002_fts5_search::Migration),
            Box::new(m20260101_000003_perf_indexes::Migration),
        ]
    }
}
