# The Mobius explainer video

How `Mobius - Explained.mp4` is made. Everything runs on this PC with tools already installed: Node, Microsoft Edge,
and the WASAPI loopback recorder from the SimpleSecurity channel repository. Nothing is downloaded.

| File | Role |
|---|---|
| `script.json` | The narration, one sentence per line, and the slide for each scene |
| `slides.html` | Draws one slide (1920 x 1080) from `script.json`, in the console's visual style |
| `shots.mjs` | Takes the dark-theme console screenshots used on the slides (console must be running) |
| `build-slides.mjs` | Renders every slide to `out/slides/NN.png` with a headless Edge |
| `record.mjs` | Records each line with Edge's natural voice (Andrew) through the headphones route |
| `sessions.cs` | Lists audio sessions per device; used as the recorder's safety gate |
| `routecheck.mjs`, `listen.mjs` | Checks where Edge's audio goes, without playing anything out loud |
| `render.html` | Builds the MP4: slides, crossfades, subtitles, narration; H.264 + AAC at 30 fps |
| `server.mjs` | Serves the repository to the slide and render pages, saves the MP4 into `out/` |

## Steps

```
node tools/video/server.mjs                     # port 5430, keep running
node tools/video/shots.mjs                      # console on 8418 with one closed loop done
node tools/video/build-slides.mjs
node tools/video/record.mjs <edge-audio-pid>    # voice window on CDP 9334, headphones plugged in
# open http://127.0.0.1:5430/tools/video/render.html in a visible Edge window, then call render()
```

## Why the recorder is careful

Edge's online voices must play through an audio device to be captured. The recorder only runs when the
narration window's audio session is on the headphones and nowhere else (checked with `sessions.exe` before every
line), and it cancels speech at once if the headphones disappear. On this PC the loopback capture follows Edge's
own volume slider, so that slider must stay up; the headphones themselves can be off your head.

# The three course demo videos (backup, synthetic voice)

`Team_Mobius_CNC418_Demo.mp4`, `_CNC411_Demo.mp4` and `_CNC419_Demo.mp4` are real recordings of the running console
with a synthetic (natural Edge) narration. They are the backup set; the plan is still to record them in our own voices with
`docs/study/7-Video-Recording-Scripts.pdf`.

| File | Role |
|---|---|
| `demo/demos.json` | Narration lines and the shot for each scene, per video |
| `demo/capture.mjs` | Drives the live console in a headless Edge and records a CDP screencast of each shot, with pointer positions |
| `demo/card.html`, `terminal.html`, `json.html` | Title card, the real start-up output, and real API payloads (API-03, API-04) |
| `demo/lines.mjs`, `demo/record-demo.mjs`, `demo/voice.html` | Narration list; each line recorded with Edge's natural voice (Andrew) from the headphones route, with the same safety gate as `record.mjs` |
| `demo/voice.ps1` | Fallback with no headphones: an offline Windows voice writes each line straight to a WAV (nothing is played) |
| `demo/render.html`, `demo/make.mjs` | Time-maps footage onto the narration, adds pointer, labels and subtitles, encodes H.264 + AAC |
| `demo/check.html`, `demo/verify.mjs` | Opens each MP4, measures duration and audio, saves a frame contact sheet |

```
py mobius.py reset ; py mobius.py                 # fresh console on 8418
node tools/video/server.mjs                       # port 5430
node tools/video/demo/capture.mjs 418             # then 411, then 419 (in this order: each builds on the last)
node tools/video/demo/lines.mjs > tools/video/out/demo/lines.json
VOICE_URL=http://127.0.0.1:5430/ node tools/video/demo/record-demo.mjs <narration-window-audio-pid>   # headphones plugged in; copy voice-andrew to voice
node tools/video/demo/make.mjs 418 411 419
node tools/video/demo/verify.mjs Team_Mobius_CNC418_Demo.mp4 Team_Mobius_CNC411_Demo.mp4 Team_Mobius_CNC419_Demo.mp4
```
