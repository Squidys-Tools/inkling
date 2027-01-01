use crate::entities::job;
use crate::repo::{
    MAX_JOBS_QUERY_LIMIT, MAX_QUERY_LIMIT, MAX_SPACES_QUERY_LIMIT, clamp_query_limit,
    clamp_query_offset,
};
use crate::{DbError, LibraryDb};
use inkling_core::{new_id, now_millis};
use inkling_protocol::{Job, JobStatus};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, Statement, TransactionTrait,
};

/// Which kinds of job a worker takes.
#[derive(Debug, Clone, Copy)]
pub enum JobKinds<'a> {
    Only(&'a [&'a str]),
    Except(&'a [&'a str]),
}

fn parse_status(raw: &str) -> JobStatus {
    match raw {
        "processing" => JobStatus::Processing,
        "completed" => JobStatus::Completed,
        "failed" => JobStatus::Failed,
        _ => JobStatus::Pending,
    }
}

fn model_to_job(m: job::Model) -> Job {
    Job {
        id: m.id,
        item_id: m.item_id,
        kind: m.kind,
        status: parse_status(&m.status),
        retry_count: u32::try_from(m.retry_count).unwrap_or(0),
        max_retries: u32::try_from(m.max_retries).unwrap_or(3),
        error_message: m.error_message,
        created_at: m.created_at,
        started_at: m.started_at,
        completed_at: m.completed_at,
        progress_current: u64::try_from(m.progress_current).unwrap_or(0),
        progress_total: m.progress_total.and_then(|v| u64::try_from(v).ok()),
        progress_message: m.progress_message,
    }
}

impl LibraryDb {
    /// Enqueues a background job for `item_id` unless an identical pending/processing job exists.
    pub async fn enqueue_job(
        &self,
        item_id: &str,
        kind: &str,
        max_retries: u32,
    ) -> Result<Job, DbError> {
        if let Some(existing) = job::Entity::find()
            .filter(job::Column::ItemId.eq(item_id))
            .filter(job::Column::Kind.eq(kind))
            .filter(job::Column::Status.is_in(["pending", "processing"]))
            .one(self.conn())
            .await?
        {
            return Ok(model_to_job(existing));
        }

        let inserted = job::ActiveModel {
            id: Set(new_id()),
            item_id: Set(item_id.to_owned()),
            kind: Set(kind.to_owned()),
            status: Set("pending".to_owned()),
            retry_count: Set(0),
            max_retries: Set(i32::try_from(max_retries).unwrap_or(3)),
            error_message: Set(None),
            created_at: Set(now_millis()),
            started_at: Set(None),
            completed_at: Set(None),
            worker_id: Set(None),
            lease_until: Set(None),
            progress_current: Set(0),
            progress_total: Set(None),
            progress_message: Set(None),
        }
        .insert(self.conn())
        .await?;
        Ok(model_to_job(inserted))
    }

    /// Atomically claims the oldest pending job for `worker_id` with a lease of `lease_ms`.
    ///
    /// Uses a conditional `WHERE id = ? AND status = 'pending'` update checking `rows_affected`
    /// so concurrent workers across pooled connections can never double-claim the same job.
    pub async fn claim_next_job(
        &self,
        worker_id: &str,
        lease_ms: i64,
    ) -> Result<Option<Job>, DbError> {
        self.claim_next_job_of(worker_id, lease_ms, JobKinds::Except(&[]))
            .await
    }

    /// [`Self::claim_next_job`] among some kinds of job only, so that one worker's
    /// slow work never stands in front of another's.
    pub async fn claim_next_job_of(
        &self,
        worker_id: &str,
        lease_ms: i64,
        kinds: JobKinds<'_>,
    ) -> Result<Option<Job>, DbError> {
        for _ in 0..32 {
            let wanted = match kinds {
                JobKinds::Only(kinds) => job::Column::Kind.is_in(kinds.iter().copied()),
                JobKinds::Except(kinds) => job::Column::Kind.is_not_in(kinds.iter().copied()),
            };
            let Some(candidate) = job::Entity::find()
                .filter(job::Column::Status.eq("pending"))
                .filter(wanted)
                .order_by_asc(job::Column::CreatedAt)
                .order_by_asc(job::Column::Id)
                .one(self.conn())
                .await?
            else {
                return Ok(None);
            };

            let now = now_millis();
            let lease_until = now.saturating_add(lease_ms);
            let res = job::Entity::update_many()
                .col_expr(job::Column::Status, Expr::value("processing"))
                .col_expr(job::Column::StartedAt, Expr::value(now))
                .col_expr(job::Column::WorkerId, Expr::value(worker_id.to_owned()))
                .col_expr(job::Column::LeaseUntil, Expr::value(lease_until))
                .filter(job::Column::Id.eq(&candidate.id))
                .filter(job::Column::Status.eq("pending"))
                .exec(self.conn())
                .await?;

            if res.rows_affected == 1 {
                let mut claimed = candidate;
                "processing".clone_into(&mut claimed.status);
                claimed.started_at = Some(now);
                claimed.worker_id = Some(worker_id.to_owned());
                claimed.lease_until = Some(lease_until);
                return Ok(Some(model_to_job(claimed)));
            }
        }
        Ok(None)
    }

    /// Extends the lease on an in-flight job owned by `worker_id`.
    pub async fn heartbeat_job(
        &self,
        job_id: &str,
        worker_id: &str,
        lease_ms: i64,
    ) -> Result<bool, DbError> {
        let lease_until = now_millis().saturating_add(lease_ms);
        let res = job::Entity::update_many()
            .col_expr(job::Column::LeaseUntil, Expr::value(lease_until))
            .filter(job::Column::Id.eq(job_id))
            .filter(job::Column::Status.eq("processing"))
            .filter(job::Column::WorkerId.eq(worker_id))
            .exec(self.conn())
            .await?;
        Ok(res.rows_affected > 0)
    }

    /// Returns a claimed job to the queue without counting an attempt, for work
    /// that could not start.
    pub async fn release_job(&self, job_id: &str) -> Result<(), DbError> {
        job::Entity::update_many()
            .col_expr(job::Column::Status, Expr::value("pending"))
            .col_expr(job::Column::WorkerId, Expr::value(Option::<String>::None))
            .col_expr(job::Column::LeaseUntil, Expr::value(Option::<i64>::None))
            .filter(job::Column::Id.eq(job_id))
            .filter(job::Column::Status.eq("processing"))
            .exec(self.conn())
            .await?;
        Ok(())
    }

    /// Marks a job completed and clears its lease.
    pub async fn complete_job(&self, job_id: &str) -> Result<(), DbError> {
        job::Entity::update_many()
            .col_expr(job::Column::Status, Expr::value("completed"))
            .col_expr(job::Column::CompletedAt, Expr::value(Some(now_millis())))
            .col_expr(job::Column::WorkerId, Expr::value(Option::<String>::None))
            .col_expr(job::Column::LeaseUntil, Expr::value(Option::<i64>::None))
            .col_expr(
                job::Column::ErrorMessage,
                Expr::value(Option::<String>::None),
            )
            .filter(job::Column::Id.eq(job_id))
            .exec(self.conn())
            .await?;
        Ok(())
    }

    /// Records a job failure, requeueing to `pending` while `retry_count < max_retries`.
    pub async fn fail_job(&self, job_id: &str, message: &str) -> Result<JobStatus, DbError> {
        let existing = job::Entity::find_by_id(job_id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(job_id.to_owned()))?;
        let next_retry = existing.retry_count.saturating_add(1);
        let terminal = next_retry >= existing.max_retries;
        let next_status = if terminal { "failed" } else { "pending" };

        let mut active: job::ActiveModel = existing.into();
        active.retry_count = Set(next_retry);
        active.status = Set(next_status.to_owned());
        active.error_message = Set(Some(message.to_owned()));
        active.worker_id = Set(None);
        active.lease_until = Set(None);
        if terminal {
            active.completed_at = Set(Some(now_millis()));
        }
        active.update(self.conn()).await?;
        Ok(parse_status(next_status))
    }

    /// Resets processing jobs whose `lease_until < now_ms` (or `NULL`) back to `pending`,
    /// or marks them `failed` when `retry_count >= max_retries`.
    pub async fn requeue_expired_leases(&self, now_ms: i64) -> Result<u64, DbError> {
        let txn = self.conn().begin().await?;
        let failed = txn
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE jobs                  SET status = 'failed',                      worker_id = NULL,                      lease_until = NULL,                      completed_at = ?1,                      error_message = COALESCE(error_message, 'job lease expired after reaching max retries')                  WHERE status = 'processing'                    AND (lease_until IS NULL OR lease_until < ?1)                    AND retry_count >= max_retries",
                [now_ms.into()],
            ))
            .await?;
        let requeued = txn
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE jobs                  SET status = 'pending',                      worker_id = NULL,                      lease_until = NULL                  WHERE status = 'processing'                    AND (lease_until IS NULL OR lease_until < ?1)                    AND retry_count < max_retries",
                [now_ms.into()],
            ))
            .await?;
        txn.commit().await?;
        Ok(failed
            .rows_affected()
            .saturating_add(requeued.rows_affected()))
    }

    /// Alias for [`Self::requeue_expired_leases`].
    pub async fn recover_expired_leases(&self, now_ms: i64) -> Result<u64, DbError> {
        self.requeue_expired_leases(now_ms).await
    }

    /// Manually retries a failed job, resetting its retry counter to 0.
    pub async fn retry_job(&self, job_id: &str) -> Result<bool, DbError> {
        let res = job::Entity::update_many()
            .col_expr(job::Column::Status, Expr::value("pending"))
            .col_expr(job::Column::RetryCount, Expr::value(0_i32))
            .col_expr(
                job::Column::ErrorMessage,
                Expr::value(Option::<String>::None),
            )
            .col_expr(job::Column::CompletedAt, Expr::value(Option::<i64>::None))
            .filter(job::Column::Id.eq(job_id))
            .filter(job::Column::Status.eq("failed"))
            .exec(self.conn())
            .await?;
        Ok(res.rows_affected > 0)
    }

    /// Lists jobs associated with any of the given item IDs, bounded by query limits.
    pub async fn jobs_for(&self, item_ids: &[String]) -> Result<Vec<Job>, DbError> {
        if item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let max_ids = usize::try_from(MAX_SPACES_QUERY_LIMIT).unwrap_or(500);
        let bounded = &item_ids[..item_ids.len().min(max_ids)];
        let rows = job::Entity::find()
            .filter(job::Column::ItemId.is_in(bounded.iter().map(String::as_str)))
            .order_by_desc(job::Column::CreatedAt)
            .limit(MAX_JOBS_QUERY_LIMIT)
            .all(self.conn())
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(model_to_job(row));
        }
        Ok(out)
    }

    /// Lists recent jobs using strictly capped `limit` and `offset` bounds.
    pub async fn list_jobs_paginated(&self, limit: u32, offset: u64) -> Result<Vec<Job>, DbError> {
        let take = clamp_query_limit(limit, MAX_QUERY_LIMIT);
        let skip = clamp_query_offset(offset);
        let rows = job::Entity::find()
            .order_by_desc(job::Column::CreatedAt)
            .limit(take)
            .offset(skip)
            .all(self.conn())
            .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(model_to_job(row));
        }
        Ok(out)
    }

    /// Jobs waiting or running while one is running, and none otherwise: a job can wait
    /// for days for its model to download, and nothing is being worked on meanwhile.
    pub async fn busy_jobs(&self) -> Result<u64, DbError> {
        let running = job::Entity::find()
            .filter(job::Column::Status.eq("processing"))
            .count(self.conn())
            .await?;
        if running == 0 {
            return Ok(0);
        }
        self.active_jobs().await
    }

    /// Counts jobs currently `pending` or `processing`.
    pub async fn active_jobs(&self) -> Result<u64, DbError> {
        Ok(job::Entity::find()
            .filter(job::Column::Status.is_in(["pending", "processing"]))
            .count(self.conn())
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::CreateNoteInput;

    #[tokio::test]
    async fn leased_job_lifecycle_retries_and_recovers_expired_leases() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Doc".to_owned()),
                body: "content".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        let j1 = db
            .enqueue_job(&note.detail.id, "embed", 2)
            .await
            .expect("enq");
        let j1_dup = db
            .enqueue_job(&note.detail.id, "embed", 2)
            .await
            .expect("dup");
        assert_eq!(j1.id, j1_dup.id);
        assert_eq!(db.active_jobs().await.expect("active"), 1);

        let claimed = db
            .claim_next_job("worker-a", 1_000)
            .await
            .expect("claim")
            .expect("job");
        assert_eq!(claimed.status, JobStatus::Processing);
        assert!(
            db.claim_next_job("worker-b", 1_000)
                .await
                .expect("empty")
                .is_none()
        );

        // Simulate expired lease recovery.
        let recovered = db
            .recover_expired_leases(now_millis() + 10_000)
            .await
            .expect("recover");
        assert_eq!(recovered, 1);

        let reclaimed = db
            .claim_next_job("worker-b", 5_000)
            .await
            .expect("reclaim")
            .expect("job");
        assert!(
            db.heartbeat_job(&reclaimed.id, "worker-b", 5_000)
                .await
                .expect("hb")
        );

        // First failure requeues; second failure marks failed; retry resets.
        assert_eq!(
            db.fail_job(&reclaimed.id, "transient")
                .await
                .expect("fail 1"),
            JobStatus::Pending
        );
        assert_eq!(
            db.fail_job(&reclaimed.id, "fatal").await.expect("fail 2"),
            JobStatus::Failed
        );
        assert_eq!(db.active_jobs().await.expect("active 0"), 0);
        assert!(db.retry_job(&reclaimed.id).await.expect("retry"));
        assert_eq!(db.active_jobs().await.expect("active 1"), 1);

        db.complete_job(&reclaimed.id).await.expect("complete");
        assert_eq!(db.active_jobs().await.expect("done"), 0);
    }

    #[tokio::test]
    async fn concurrent_workers_never_double_claim_the_same_job() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = LibraryDb::open(dir.path().join("jobs.sqlite"))
            .await
            .expect("open");

        let mut expected_ids = std::collections::HashSet::new();
        for idx in 0..3 {
            let note = db
                .create_note(CreateNoteInput {
                    title: Some(format!("Doc {idx}")),
                    body: "content".to_owned(),
                    metadata: None,
                    sample: None,
                })
                .await
                .expect("note");
            let job = db
                .enqueue_job(&note.detail.id, "embed", 3)
                .await
                .expect("enqueue");
            expected_ids.insert(job.id);
        }

        let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(8));
        let mut handles = Vec::new();
        for w in 0..8 {
            let db_clone = db.clone();
            let b = std::sync::Arc::clone(&barrier);
            handles.push(tokio::spawn(async move {
                b.wait().await;
                db_clone
                    .claim_next_job(&format!("worker-{w}"), 30_000)
                    .await
                    .expect("claim")
            }));
        }

        let mut claimed_ids = Vec::new();
        for handle in handles {
            if let Some(job) = handle.await.expect("join") {
                claimed_ids.push(job.id);
            }
        }

        let unique: std::collections::HashSet<String> = claimed_ids.iter().cloned().collect();
        assert_eq!(claimed_ids.len(), 3);
        assert_eq!(unique.len(), 3);
        assert_eq!(unique, expected_ids);
    }

    #[tokio::test]
    async fn requeue_expired_leases_retries_stale_and_fails_exhausted_jobs() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("Retryable".to_owned()),
                body: "a".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n1");
        let n2 = db
            .create_note(CreateNoteInput {
                title: Some("Exhausted".to_owned()),
                body: "b".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n2");

        let retryable = db
            .enqueue_job(&n1.detail.id, "extract-url", 2)
            .await
            .expect("enq 1");
        let exhausted = db
            .enqueue_job(&n2.detail.id, "extract-url", 0)
            .await
            .expect("enq 2");

        let c1 = db
            .claim_next_job("worker-1", 1_000)
            .await
            .expect("claim 1")
            .expect("job 1");
        let c2 = db
            .claim_next_job("worker-2", 1_000)
            .await
            .expect("claim 2")
            .expect("job 2");
        assert_ne!(c1.id, c2.id);

        // Unexpired leases must not be touched.
        assert_eq!(db.requeue_expired_leases(0).await.expect("not expired"), 0);

        // Once lease_until < now, retryable returns to pending and exhausted becomes failed.
        let future = now_millis() + 60_000;
        assert_eq!(db.requeue_expired_leases(future).await.expect("requeue"), 2);

        let jobs = db
            .jobs_for(&[n1.detail.id, n2.detail.id])
            .await
            .expect("jobs_for");
        let j_retry = jobs
            .iter()
            .find(|j| j.id == retryable.id)
            .expect("retryable");
        let j_fail = jobs
            .iter()
            .find(|j| j.id == exhausted.id)
            .expect("exhausted");
        assert_eq!(j_retry.status, JobStatus::Pending);
        assert_eq!(j_fail.status, JobStatus::Failed);
        assert!(j_fail.completed_at.is_some());
    }

    #[tokio::test]
    async fn direct_sql_job_updates_reject_wrong_worker_or_status_cleanly() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Note".to_owned()),
                body: "body".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        let job = db
            .enqueue_job(&note.detail.id, "embed", 2)
            .await
            .expect("enqueue");
        // Cannot heartbeat or retry a pending job.
        assert!(
            !db.heartbeat_job(&job.id, "worker-1", 5_000)
                .await
                .expect("hb pending")
        );
        assert!(!db.retry_job(&job.id).await.expect("retry pending"));

        let claimed = db
            .claim_next_job("worker-1", 5_000)
            .await
            .expect("claim")
            .expect("claimed");
        // Wrong worker cannot heartbeat.
        assert!(
            !db.heartbeat_job(&claimed.id, "worker-other", 5_000)
                .await
                .expect("hb wrong worker")
        );
        assert!(
            db.heartbeat_job(&claimed.id, "worker-1", 5_000)
                .await
                .expect("hb right worker")
        );
        // Completing an absent job is a safe no-op.
        db.complete_job("missing-job")
            .await
            .expect("absent complete");
        db.complete_job(&claimed.id).await.expect("complete");
        assert_eq!(db.active_jobs().await.expect("active"), 0);
    }

    #[tokio::test]
    async fn clamps_query_limits_and_offsets_across_item_space_and_job_queries() {
        use crate::repo::{
            MAX_QUERY_LIMIT, MAX_QUERY_OFFSET, clamp_query_limit, clamp_query_offset,
        };

        assert_eq!(clamp_query_limit(0, MAX_QUERY_LIMIT), 1);
        assert_eq!(clamp_query_limit(50, MAX_QUERY_LIMIT), 50);
        assert_eq!(
            clamp_query_limit(u32::MAX, MAX_QUERY_LIMIT),
            MAX_QUERY_LIMIT
        );
        assert_eq!(clamp_query_offset(0), 0);
        assert_eq!(clamp_query_offset(u64::MAX), MAX_QUERY_OFFSET);

        let db = LibraryDb::open_in_memory().await.expect("open");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Bounded".to_owned()),
                body: "body".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        db.enqueue_job(&note.detail.id, "embed", 2)
            .await
            .expect("enqueue");

        let items = db
            .list_active_cards_offset(u32::MAX, 0)
            .await
            .expect("offset items");
        assert_eq!(items.len(), 1);
        let beyond = db
            .list_active_cards_offset(u32::MAX, u64::MAX)
            .await
            .expect("clamped offset");
        assert_eq!(beyond.len(), 0);

        let jobs = db
            .list_jobs_paginated(u32::MAX, 0)
            .await
            .expect("paginated jobs");
        assert_eq!(jobs.len(), 1);
        let jobs_beyond = db
            .list_jobs_paginated(0, u64::MAX)
            .await
            .expect("clamped jobs offset");
        assert_eq!(jobs_beyond.len(), 0);

        let spaces = db.list_spaces().await.expect("spaces");
        assert_eq!(spaces.len(), 0);
    }
}
