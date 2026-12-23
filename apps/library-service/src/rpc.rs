//! Effect RPC's worker protocol, as `packages/rpc-electron/src/server.ts` serves it:
//! `[0]` when ready, `[0, message]` or `[1]` (gone) from the client, `[1, response]` back.

use crate::cards;
use crate::database::Library;
use crate::wire::{read_frame, write_frame, MAX_FRAME_BYTES};
use serde_json::{json, Value};
use std::io;
use tokio::io::{AsyncRead, AsyncWrite};

/// The answer to a request, or `None` for one that stays open.
fn answer(library: &Library, tag: &str, payload: &Value) -> Option<Result<Value, String>> {
    Some(match tag {
        "status" => cards::status(library),
        "cards" => cards::page(library, payload),
        "cardsById" => cards::by_id(library, payload),
        "itemContent" => cards::content(library, payload),
        "spaces" => cards::spaces(library),
        "sampleCount" => cards::sample_count(library),
        "onboardingCompleted" => cards::onboarding_completed(library),
        // Nothing writes through this service yet, so there is no change to tell of.
        "changes" => return None,
        _ => Err(format!("{tag} is not available in this service yet")),
    })
}

pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    library: &Library,
) -> io::Result<()> {
    write_frame(stream, &json!([0])).await?;
    loop {
        let envelope = read_frame(stream, MAX_FRAME_BYTES).await?;
        if envelope[0] == 1 {
            return Ok(());
        }
        let message = &envelope[1];
        let response = match message["_tag"].as_str() {
            Some("Ping") => json!({ "_tag": "Pong" }),
            Some("Request") => {
                let tag = message["tag"].as_str().unwrap_or_default();
                let exit = match answer(library, tag, &message["payload"]) {
                    Some(Ok(value)) => json!({ "_tag": "Success", "value": value }),
                    Some(Err(reason)) => json!({
                        "_tag": "Failure",
                        "cause": [{
                            "_tag": "Fail",
                            "error": { "_tag": "LibraryError", "message": reason },
                        }],
                    }),
                    None => continue,
                };
                json!({ "_tag": "Exit", "requestId": message["id"], "exit": exit })
            }
            // Acknowledgements and interrupts of the stream that never sends.
            _ => continue,
        };
        write_frame(stream, &json!([1, response])).await?;
    }
}
