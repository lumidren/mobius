# docs

| Folder | What is in it |
|---|---|
| [`submission/`](submission) | The three course reports, the integration appendix, the final SRS, the business model canvas, the submission index and the self-contained OpenAPI file, named as the brief asks (`Team_Mobius_…`). |
| [`architecture/`](architecture) | `ARCHITECTURE.md`, `CONTRACTS.md`, `BUSINESS_CANVAS.md` and the decision records in `adr/`. |
| [`samples/`](samples) | Real JSON and SARIF captured from measured runs: the four contracts, the confusion matrix, the optimiser, the BIA, the trace. |
| [`brand/`](brand) | The logo kit: symbol, wordmark, lockups, app icon, favicon, README banner. |
| [`img/`](img) | Console screenshots used by the README and the reports. |
| [`source/`](source) | The HTML the PDFs are built from: `reports/` (reports, appendix, SRS) and `design/` (canvas, submission index). |
| `openapi.json` | OpenAPI 3.0 for the cross-course API; the schemas it points to are in `mobius/core/schemas`. |

## Rebuilding

| Output | Source | Command |
|---|---|---|
| `submission/Team_Mobius_*` reports, appendix, SRS | `source/reports/*.html` | `py tools/build_reports.py` |
| `submission/Team_Mobius_Business_Model_Canvas.pdf`, `_Submission_Index.pdf` | `source/design/*.html` | `py tools/build_design.py` |
| `submission/Team_Mobius_OpenAPI.json` | `openapi.json` + `mobius/core/schemas` | `py tools/bundle_openapi.py` |
| `img/*.png` | the running console | `py tools/screenshots.py` |
| `brand/*` | generated | `py tools/brand/make_logo.py kit docs/brand` |
