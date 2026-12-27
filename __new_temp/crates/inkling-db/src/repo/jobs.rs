use crate::entities::job;
use crate::{DbError, LibraryDb};
use inkling_core::{new_id, now_millis};
use inkling_protocol::{Job, JobStatus};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
    Set, TransactionTrait,
};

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
    pub async fn claim_next_job(
        &self,
        worker_id: &str,
        lease_ms: i64,
    ) -> Result<Option<Job>, DbError> {
        let txn = self.conn().begin().await?;
        let Some(candidate) = job::Entity::find()
            .filter(job::Column::Status.eq("pending"))
            .order_by_asc(job::Column::CreatedAt)
            .one(&txn)
            .await?
        else {
            txn.commit().await?;
            return Ok(None);
        };

        let now = now_millis();
        let mut active: job::ActiveModel = candidate.into();
        active.status = Set("processing".to_owned());
        active.started_at = Set(Some(now));
        active.worker_id = Set(Some(worker_id.to_owned()));
        active.lease_until = Set(Some(now.saturating_add(lease_ms)));
        let claimed = active.update(&txn).await?;
        txn.commit().await?;
        Ok(Some(model_to_job(claimed)))
    }

    /// Extends the lease on an in-flight job owned by `worker_id`.
    pub async fn heartbeat_job(
        &self,
        job_id: &str,
        worker_id: &str,
        lease_ms: i64,
    ) -> Result<bool, DbError> {
        let Some(existing) = job::Entity::find_by_id(job_id.to_owned())
            .filter(job::Column::Status.eq("processing"))
            .filter(job::Column::WorkerId.eq(worker_id))
            .one(self.conn())
            .await?
        else {
            return Ok(false);
        };
        let mut active: job::ActiveModel = existing.into();
        active.lease_until = Set(Some(now_millis().saturating_add(lease_ms)));
        active.update(self.conn()).await?;
        Ok(true)
    }

    /// Marks a job completed and clears its lease.
    pub async fn complete_job(&self, job_id: &str) -> Result<(), DbError> {
        let Some(existing) = job::Entity::find_by_id(job_id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(());
        };
        let mut active: job::ActiveModel = existing.into();
        active.status = Set("completed".to_owned());
        active.completed_at = Set(Some(now_millis()));
        active.worker_id = Set(None);
        active.lease_until = Set(None);
        active.error_message = Set(None);
        active.update(self.conn()).await?;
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

    /// Recovers processing jobs whose leases expired before `now_ms`.
    pub async fn recover_expired_leases(&self, now_ms: i64) -> Result<u64, DbError> {
        let stale = job::Entity::find()
            .filter(job::Column::Status.eq("processing"))
            .filter(
                Condition::any()
                    .add(job::Column::LeaseUntil.is_null())
                    .add(job::Column::LeaseUntil.lte(now_ms)),
            )
            .all(self.conn())
            .await?;

        let mut recovered = 0u64;
        for row in stale {
            let mut active: job::ActiveModel = row.into();
            active.status = Set("pending".to_owned());
            active.worker_id = Set(None);
            active.lease_until = Set(None);
            active.update(self.conn()).await?;
            recovered += 1;
        }
        Ok(recovered)
    }

    /// Manually retries a failed job, resetting its retry counter to 0.
    pub async fn retry_job(&self, job_id: &str) -> Result<bool, DbError> {
        let Some(existing) = job::Entity::find_by_id(job_id.to_owned())
            .filter(job::Column::Status.eq("failed"))
            .one(self.conn())
            .await?
        else {
            return Ok(false);
        };
        let mut active: job::ActiveModel = existing.into();
        active.status = Set("pending".to_owned());
        active.retry_count = Set(0);
        active.error_message = Set(None);
        active.completed_at = Set(None);
        active.update(self.conn()).await?;
        Ok(true)
    }

    /// Lists all jobs associated with any of the given item IDs.
    pub async fn jobs_for(&self, item_ids: &[String]) -> Result<Vec<Job>, DbError> {
        if item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = job::Entity::find()
            .filter(job::Column::ItemId.is_in(item_ids.iter().cloned()))
            .order_by_desc(job::Column::CreatedAt)
            .all(self.conn())
            .await?;
        Ok(rows.into_iter().map(model_to_job).collect())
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
}
