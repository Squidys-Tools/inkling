//! Bounded server-streaming change feed for `LibraryService/WatchChanges`.

use crate::services::convert::pb_change_event;
#[cfg(test)]
use crate::state::MAX_CONSECUTIVE_WATCH_LAGS;
use crate::state::WatchSubscriberLease;
use connectrpc::{ConnectError, ErrorCode, ServiceStream};
use futures_util::StreamExt;
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::LibraryChange;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

#[cfg(test)]
pub(super) fn watch_changes_stream(
    rx: broadcast::Receiver<LibraryChange>,
) -> ServiceStream<pb::WatchChangesResponse> {
    watch_changes_stream_bounded(rx, None, MAX_CONSECUTIVE_WATCH_LAGS)
}

pub(super) fn watch_changes_stream_bounded(
    rx: broadcast::Receiver<LibraryChange>,
    lease: Option<WatchSubscriberLease>,
    max_consecutive_lags: u32,
) -> ServiceStream<pb::WatchChangesResponse> {
    let stream = futures_util::stream::unfold(
        (BroadcastStream::new(rx), lease, 0_u32, false),
        move |(mut inner, lease, mut consecutive_lags, terminated)| async move {
            if terminated {
                return None;
            }
            let item = inner.next().await?;
            match item {
                Ok(change) => {
                    consecutive_lags = 0;
                    Some((
                        Ok(pb_change_event(change)),
                        (inner, lease, consecutive_lags, false),
                    ))
                }
                Err(BroadcastStreamRecvError::Lagged(skipped)) => {
                    consecutive_lags = consecutive_lags.saturating_add(1);
                    if consecutive_lags > max_consecutive_lags {
                        tracing::warn!(
                            skipped,
                            consecutive_lags,
                            "watch_changes subscriber exceeded lag threshold; closing stream"
                        );
                        return Some((
                            Err(ConnectError::new(
                                ErrorCode::ResourceExhausted,
                                "WatchChanges subscriber lagged beyond queue depth threshold",
                            )),
                            (inner, lease, consecutive_lags, true),
                        ));
                    }
                    tracing::warn!(
                        skipped,
                        consecutive_lags,
                        "watch_changes subscriber lagged; emitting synthetic SpacesChanged resync"
                    );
                    Some((
                        Ok(pb_change_event(LibraryChange::SpacesChanged {})),
                        (inner, lease, consecutive_lags, false),
                    ))
                }
            }
        },
    );
    Box::pin(stream)
}
