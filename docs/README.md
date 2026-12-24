# docs

| Folder | What is in it |
|---|---|
| [`submission/`](submission) | **What we hand in.** The three course reports, the integration appendix, the final SRS and the business model canvas, named as the brief asks (`Team_Mobius_…`). |
| [`study/`](study) | **What we read before the defence.** Start with `1-Simple-Explainer`, then the slides, then the Docker run guide. `more/` holds the older, longer guides. |
| [`samples/`](samples) | Real JSON and SARIF captured from measured runs: the four contracts, the confusion matrix, the optimiser, the BIA, the trace. |
| [`adr/`](adr) | Architecture decision records. |
| [`brand/`](brand) | The logo kit: symbol, wordmark, lockups, app icon, favicon, README banner. |
| [`img/`](img) | Console screenshots used by the README, the reports and the slides. |
| [`paperwork/`](paperwork) | Course paperwork from the early steps (background, team contract, proposal). |
| `openapi.json` | OpenAPI 3.0 for the cross-course API; the schemas it points to are in `mobius/core/schemas`. |
| `ARCHITECTURE.md`, `CONTRACTS.md`, `BUSINESS_CANVAS.md` | The same material in Markdown. |

## Study order

1. `study/1-Simple-Explainer.pdf`: every part in plain words, what to click, the numbers, the likely questions.
2. `study/2-Defence-Slides.pdf`: the deck for the 15-minute live slot.
3. `study/3-Run-With-Docker.txt`: how to start the stack on the defence laptop.
4. `study/4-Explained-A-to-Z.pdf`: the deep version, all 59 features.
5. `study/5-Defence-Questions-and-Traceability.pdf`: the question bank and the SRS trace.
6. `study/6-Hand-In-Checklist.pdf`: one page, what is done and what is left.
7. `study/7-Video-Recording-Scripts.pdf`: what to click and say in each of the three demo videos, and how to record them.

## Sources and rebuilding

| Output | Source | Command |
|---|---|---|
| `submission/Team_Mobius_*` reports, appendix, SRS | `reports/*.html` | `py tools/build_reports.py` |
| `study/1`, `2`, `6`, `7` and the canvas | `design/*.html` | `py tools/build_design.py` |
| `study/4`, `5` and `study/more/*` | `src/*.html` | `py tools/build_docs.py` |
| `img/*.png` | the running console | `py tools/screenshots.py` |
| `brand/*` | generated | `py tools/brand/make_logo.py kit docs/brand` |
