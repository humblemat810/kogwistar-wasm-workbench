//! Single-writer browser synchronization messages and cursor guard.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// The browser sync protocol version.
pub const SYNC_PROTOCOL_VERSION: u32 = 1;

/// The effect owner's write lease for one namespace.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WriterLease {
    pub protocol_version: u32,
    pub namespace: String,
    pub writer_id: String,
    pub epoch: u64,
}

impl WriterLease {
    /// Build and validate a writer lease.
    pub fn new(
        namespace: impl Into<String>,
        writer_id: impl Into<String>,
        epoch: u64,
    ) -> Result<Self, SyncError> {
        let lease = Self {
            protocol_version: SYNC_PROTOCOL_VERSION,
            namespace: namespace.into(),
            writer_id: writer_id.into(),
            epoch,
        };
        lease.validate()?;
        Ok(lease)
    }

    /// Validate the lease's protocol and ownership coordinates.
    pub fn validate(&self) -> Result<(), SyncError> {
        if self.protocol_version != SYNC_PROTOCOL_VERSION {
            return Err(SyncError::UnsupportedProtocolVersion(self.protocol_version));
        }
        if self.namespace.trim().is_empty() {
            return Err(SyncError::EmptyNamespace);
        }
        if self.writer_id.trim().is_empty() {
            return Err(SyncError::EmptyWriterId);
        }
        if self.epoch == 0 {
            return Err(SyncError::InvalidEpoch);
        }
        Ok(())
    }
}

/// One event copied from the Core namespace-local event log.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SyncEventEnvelope {
    pub protocol_version: u32,
    pub namespace: String,
    pub seq: i64,
    pub event_id: String,
    pub payload: Value,
}

/// A contiguous batch of Core events.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SyncBatch {
    pub protocol_version: u32,
    pub namespace: String,
    pub writer_epoch: u64,
    pub from_seq: i64,
    pub through_seq: i64,
    pub events: Vec<SyncEventEnvelope>,
}

/// The durable browser projection checkpoint.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionCheckpoint {
    pub protocol_version: u32,
    pub namespace: String,
    pub writer_epoch: u64,
    pub last_seq: i64,
    pub projection_version: u32,
}

/// A sync protocol failure.
#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum SyncError {
    #[error("unsupported sync protocol version: {0}")]
    UnsupportedProtocolVersion(u32),
    #[error("the sync namespace must not be empty")]
    EmptyNamespace,
    #[error("the sync writer id must not be empty")]
    EmptyWriterId,
    #[error("the sync writer epoch must be positive")]
    InvalidEpoch,
    #[error("the sync batch is empty")]
    EmptyBatch,
    #[error("the sync batch namespace does not match the writer lease")]
    NamespaceMismatch,
    #[error("the sync batch writer epoch is stale")]
    StaleWriterEpoch,
    #[error("the sync sequence gap is expected {expected}, received {received}")]
    SequenceGap { expected: i64, received: i64 },
    #[error("the sync batch range is invalid")]
    InvalidBatchRange,
}

/// The browser cursor and the lease that currently owns its namespace.
#[derive(Clone, Debug, PartialEq)]
pub struct NamespaceSyncState {
    lease: WriterLease,
    checkpoint: ProjectionCheckpoint,
}

impl NamespaceSyncState {
    /// Start a namespace cursor at sequence zero.
    pub fn new(lease: WriterLease) -> Result<Self, SyncError> {
        lease.validate()?;
        Ok(Self {
            checkpoint: ProjectionCheckpoint {
                protocol_version: SYNC_PROTOCOL_VERSION,
                namespace: lease.namespace.clone(),
                writer_epoch: lease.epoch,
                last_seq: 0,
                projection_version: 1,
            },
            lease,
        })
    }

    /// Validate and atomically advance over one contiguous event batch.
    pub fn apply_batch(&mut self, batch: &SyncBatch) -> Result<ProjectionCheckpoint, SyncError> {
        self.validate_batch(batch)?;
        self.checkpoint = ProjectionCheckpoint {
            protocol_version: SYNC_PROTOCOL_VERSION,
            namespace: batch.namespace.clone(),
            writer_epoch: batch.writer_epoch,
            last_seq: batch.through_seq,
            projection_version: self.checkpoint.projection_version,
        };
        Ok(self.checkpoint.clone())
    }

    /// The current durable checkpoint.
    pub fn checkpoint(&self) -> &ProjectionCheckpoint {
        &self.checkpoint
    }

    fn validate_batch(&self, batch: &SyncBatch) -> Result<(), SyncError> {
        if batch.protocol_version != SYNC_PROTOCOL_VERSION {
            return Err(SyncError::UnsupportedProtocolVersion(
                batch.protocol_version,
            ));
        }
        if batch.namespace != self.lease.namespace || batch.namespace != self.checkpoint.namespace {
            return Err(SyncError::NamespaceMismatch);
        }
        if batch.writer_epoch != self.lease.epoch {
            return Err(SyncError::StaleWriterEpoch);
        }
        if batch.events.is_empty() {
            return Err(SyncError::EmptyBatch);
        }
        let expected = self.checkpoint.last_seq + 1;
        if batch.from_seq != expected {
            return Err(SyncError::SequenceGap {
                expected,
                received: batch.from_seq,
            });
        }
        let last_event_seq = batch
            .events
            .last()
            .map(|event| event.seq)
            .unwrap_or_default();
        if batch.through_seq != last_event_seq {
            return Err(SyncError::InvalidBatchRange);
        }
        for (offset, event) in batch.events.iter().enumerate() {
            if event.protocol_version != SYNC_PROTOCOL_VERSION {
                return Err(SyncError::UnsupportedProtocolVersion(
                    event.protocol_version,
                ));
            }
            if event.namespace != batch.namespace {
                return Err(SyncError::NamespaceMismatch);
            }
            let expected_seq = expected + offset as i64;
            if event.seq != expected_seq {
                return Err(SyncError::SequenceGap {
                    expected: expected_seq,
                    received: event.seq,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lease() -> WriterLease {
        WriterLease::new("browser-sync", "browser-writer", 1).unwrap()
    }

    fn event(seq: i64) -> SyncEventEnvelope {
        SyncEventEnvelope {
            protocol_version: SYNC_PROTOCOL_VERSION,
            namespace: "browser-sync".to_owned(),
            seq,
            event_id: format!("event-{seq}"),
            payload: json!({"seq": seq}),
        }
    }

    fn batch(from_seq: i64, events: Vec<SyncEventEnvelope>) -> SyncBatch {
        SyncBatch {
            protocol_version: SYNC_PROTOCOL_VERSION,
            namespace: "browser-sync".to_owned(),
            writer_epoch: 1,
            from_seq,
            through_seq: events.last().map(|event| event.seq).unwrap_or(from_seq - 1),
            events,
        }
    }

    #[test]
    fn the_protocol_version_is_explicit() {
        assert_eq!(SYNC_PROTOCOL_VERSION, 1);
        assert_eq!(lease().protocol_version, 1);
        assert_eq!(batch(1, vec![event(1)]).protocol_version, 1);
        assert_eq!(event(1).protocol_version, 1);
    }

    #[test]
    fn a_writer_lease_requires_a_namespace_and_writer() {
        assert!(WriterLease::new("", "writer", 1).is_err());
        assert!(WriterLease::new("namespace", "", 1).is_err());
        assert!(WriterLease::new("namespace", "writer", 0).is_err());
    }

    #[test]
    fn a_stale_writer_epoch_is_rejected() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        let mut stale = batch(1, vec![event(1)]);
        stale.writer_epoch = 0;
        assert_eq!(state.apply_batch(&stale), Err(SyncError::StaleWriterEpoch));
        assert_eq!(state.checkpoint().last_seq, 0);
    }

    #[test]
    fn a_batch_for_another_namespace_is_rejected() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        let mut foreign = batch(1, vec![event(1)]);
        foreign.namespace = "other-sync".to_owned();
        foreign.events[0].namespace = "other-sync".to_owned();
        assert_eq!(
            state.apply_batch(&foreign),
            Err(SyncError::NamespaceMismatch)
        );
    }

    #[test]
    fn a_contiguous_batch_advances_the_cursor() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        let checkpoint = state
            .apply_batch(&batch(1, vec![event(1), event(2)]))
            .unwrap();
        assert_eq!(checkpoint.last_seq, 2);
        assert_eq!(checkpoint.namespace, "browser-sync");
        assert_eq!(checkpoint.writer_epoch, 1);
    }

    #[test]
    fn a_sequence_gap_is_rejected_without_advancing() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        assert_eq!(
            state.apply_batch(&batch(2, vec![event(2)])),
            Err(SyncError::SequenceGap {
                expected: 1,
                received: 2,
            })
        );
        assert_eq!(state.checkpoint().last_seq, 0);
    }

    #[test]
    fn an_invalid_batch_range_is_rejected() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        let mut invalid = batch(1, vec![event(1), event(2)]);
        invalid.through_seq = 3;
        assert_eq!(
            state.apply_batch(&invalid),
            Err(SyncError::InvalidBatchRange)
        );
    }

    #[test]
    fn a_checkpoint_round_trips() {
        let mut state = NamespaceSyncState::new(lease()).unwrap();
        state
            .apply_batch(&batch(1, vec![event(1), event(2)]))
            .unwrap();
        let encoded = serde_json::to_string(state.checkpoint()).unwrap();
        let decoded: ProjectionCheckpoint = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, *state.checkpoint());
    }
}
