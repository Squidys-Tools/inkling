# Video player

A saved video with a saved file reference opens in the video stage. When playback works, clicking the video or Play toggles play and pause, the slider seeks, the time readout shows position and duration when known, and Mute/Unmute changes audio. When playback fails, the stage keeps any available cover picture and explains that the video cannot play here; Linux adds the GStreamer requirement. Switching to Edit or leaving the stage releases the player. A video row with no saved file reference opens as a saved page instead.

## User path

- Open a video card. Keys are `detail-video`, `detail-video-play`, `detail-video-seek`, `detail-video-mute`, and `detail-video-failed`.
- Click `detail-reader-toggle` to move between the video stage and Edit.

## Prove it live

The interactive demo fixture round-trips video rows as articles, so it is not valid free-form proof of this feature.

1. Run the focused Runtime test below for the failure state and Edit release.
2. If a future fixture preserves video rows and valid video files, open one live, inspect playback controls, play/pause, seek, mute, snapshot, and audit.
3. Positive playback has no dedicated current automated test because the fixtures carry no valid video file; say so when changing playback behavior.

## Automated coverage

- `cargo test -p inkling-app --test video_stage`: an invalid video file reaches `detail-video-failed`, keeps its detail text path available through Edit, and releases the player there.
- Static scene `site-library` covers video card presentation, not the player stage.
- There is no dedicated current positive playback, seek, mute, keyboard-control, or static player-stage test; say so when changing them.

## Left out

Codec support, hardware acceleration, audio output, HDR, and Linux GStreamer plugin availability are host media integration. Do not treat a missing host codec as a layout regression; use the failure-state proof.
