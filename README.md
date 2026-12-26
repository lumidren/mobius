<p align="center">
  <img src="docs/brand/readme-banner.png" alt="Mobius: Red, Blue and GRC as one closed loop" width="100%">
</p>

<p align="center">
  <a href="https://github.com/lumidren/mobius/actions/workflows/ci.yml"><img src="https://github.com/lumidren/mobius/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/python-3.12-4f54e0" alt="Python 3.12">
  <img src="https://img.shields.io/badge/dependencies-0-4f54e0" alt="zero dependencies">
  <img src="https://img.shields.io/badge/tests-147-4f54e0" alt="147 tests">
  <img src="https://img.shields.io/badge/SRS%20features-59%2F59-4f54e0" alt="59 of 59 SRS features">
  <img src="https://img.shields.io/badge/deploy-docker%20compose-4f54e0" alt="docker compose">
</p>

<p align="center">
  <a href="#run-it">Run it</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#measured-results">Results</a> ·
  <a href="#inside-the-console">Screens</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="docs/submission">Submission</a> ·
  <a href="docs/study">Study pack</a>
</p>

---

Most organisations run offence, defence and governance as three teams that hand each other PDFs. **Mobius joins them into one loop.** GRC says which systems matter most. Red attacks those and reports only what it can prove. Blue detects the attack, explains why it fired, and contains it without taking the business down. GRC then recalculates risk, in money, from what really happened, and that decides what the next exercise targets.

Every hand-over is a real, schema-checked API call between separate services, and every step of one exercise is joined by a single run ID you can follow from the asset to the after-action review.

Built for the integrated cybersecurity capstone: **CNC 418** Red · **CNC 411** Blue · **CNC 419** GRC.

## Run it

**Docker (the graded layout, four microservices):**

```bash
docker compose up --build -d        # grc :8419 · red :8420 · blue :8421 · lab (internal)
docker compose run --rm purple      # drive the closed loop across the services; ends with ALL SMOKE CHECKS PASSED
docker compose down -v              # stop and delete the demo data
```

**Without Docker (one process, the whole console on one port):**

```bash
py mobius.py                        # open http://127.0.0.1:8418 and pick the CISO persona
```

No install step: Python 3.12 and the standard library only. Edge or Chrome is used headless to prove script execution (the Docker image ships Chromium). On Linux and macOS use `python3`.

<details>
<summary><b>Every other command</b></summary>

| Goal | Command |
|---|---|
| Full loop in the terminal | `py mobius.py demo` |
| Fault-injection suite | `py mobius.py chaos` |
| All tests | `py mobius.py test` |
| An "unseen" lab build with different routes | `py mobius.py serve --variant delta7` |
| One subsystem alone, peers from mock JSON | `MOBIUS_MODE=standalone py mobius.py serve --service blue` |
| Docker, each subsystem alone with mock peers | `docker compose -f docker-compose.standalone.yml up --build` |
| Docker, everything in one container (Mission control) | `docker compose -p mobius-all -f docker-compose.allinone.yml up --build -d` |
| Clear the demo database | `py mobius.py reset` |
| Retake the screenshots | `py tools/screenshots.py` (console running, one loop done) |

Settings are environment variables; [`.env.example`](.env.example) lists every one with its default and no secrets. Demo personas sign in with one click; their details are in `mobius/data/demo_users.json`. A step-by-step guide for the defence laptop is in [`docs/study/3-Run-With-Docker.txt`](docs/study/3-Run-With-Docker.txt).

</details>

## How it works

<p align="center"><img src="docs/img/architecture.png" alt="Architecture: Red, GRC and Blue services, the API gateway and the isolated lab" width="100%"></p>

| | **Red** · CNC 418 | **Blue** · CNC 411 | **GRC** · CNC 419 |
|---|---|---|---|
| **Job** | Prove which weaknesses are really exploitable | Detect, explain and contain the attack | Turn findings and incidents into risk and decisions |
| **Engine** | Recon → hypothesis → context-aware payload → proof → chain planner, with agent memory | Five log parsers → one schema → 10 ATT&CK rules + a behaviour model → exact SHAP → SOAR | Eight frameworks as clauses, unseen-PDF ingestion, mapping with rationale, conflicts, six risk methods |
| **Guardrails** | Hard-coded target allowlist, step budget, rate governor, proof gate | Tiered autonomy, protected assets, blast-radius limit, human approval | Signed CISO sign-off, BIA arithmetic that rejects bad input, the LLM never decides |
| **Output** | Verified findings as JSON and SARIF 2.1.0 (API-03) | Incidents with MTTD, MTTC, MTTR (API-04) and validated virtual patches | Live risk register, exact safeguard optimiser, policies, breach clocks, after-action reviews |

**The four contracts** are frozen JSON Schemas in [`mobius/core/schemas`](mobius/core/schemas), described in [`docs/openapi.json`](docs/openapi.json):

| Contract | From → to | Carries |
|---|---|---|
| `API-01` | GRC → Red, Blue | Asset profile: address, criticality tier, applicable standards |
| `API-02` | Red → lab → Blue | Attack traffic tagged with one `X-Exercise-Run-ID` |
| `API-03` | Red → GRC | Verified findings with proof, CVSS and reproduction steps |
| `API-04` | Blue → GRC | Incident with ATT&CK technique, containment and timings |

Invalid input gets HTTP 422 and nothing is stored. A repeated delivery is safe (idempotency key) and a conflicting one gets 409. If a peer is down, messages wait in an outbox and replay later. Services authenticate with HMAC-signed tokens. Everything is written to an append-only, hash-chained audit log that the database itself refuses to change.

**Three design rules hold everything together:**

- **No proof, no finding.** A real headless browser runs the script and calls back, an out-of-band listener receives the request, the database returns a computed marker, or a timing difference passes a statistical test. A guess without proof is discarded and listed with the reason.
- **The model cannot cheat.** Blue's features come from an allow-listed view of each event. The exercise run ID is not on the list, and a test checks that feature vectors are identical with and without it.
- **A language model never decides.** Every AI task has a deterministic fallback. The default provider is a local engine that needs no network. Ollama and Anthropic adapters can be switched on in Admin.

## Measured results

Everything below comes from runs of this code on 23 December 2026. Nothing is estimated. The lab, its logs and its data are synthetic. Raw captures are in [`docs/samples`](docs/samples).

**Red**, one campaign per target:

| Target | Verified | Discarded | Chains | Unverified exported | Time |
|---|---|---|---|---|---|
| Payments portal (web) | 25 | 10 | 4 | 0 | 18 s |
| Support chatbot (LLM) | 5 | 0 | 1 | 0 | 5 s |
| Mobile banking API | 6 | 2 | 1 | 0 | 1 s |

Worst chains: administrator session takeover (CVSS 9.3, four proven steps), forged admin token on the mobile API (9.8), admin console reached with a leaked key (9.1). On two re-skinned "unseen" builds, with different routes and parameter names, the same agent proved 22 and 20 findings.

**Blue**, behaviour model on 433 held-out labelled windows:

| TP | TN | FP | FN | Precision | Recall | F1 | AUC |
|---|---|---|---|---|---|---|---|
| 228 | 195 | 1 | 9 | 0.996 | 0.962 | 0.979 | 0.993 |

On eight stealth attack variants the model never saw, 160 of 160 windows were alerted or escalated to a human. Eleven virtual patches were validated by replaying Red's own proof of concept (HTTP 200 before, 403 after, normal traffic still 200).

**GRC**, closed loop on the payments portal: mean residual risk **21.7** before the exercise, **34.6** once Red proved its findings, **21.5** after Blue's containment and patches. The budget optimiser at USD 250,000 solves the portfolio exactly by branch and bound (16,384 combinations, 635 explored): a USD 242,000 selection cuts yearly expected loss from USD 2.48 M to USD 1.03 M (58.5 %), return on security investment 4.99.

**Integration**: one run leaves 106 trace entries joined by its run ID. 13 of 13 fault-injection tests pass (duplicates, conflicts, malformed JSON, out-of-order events, peer outage with replay, AI timeout). In the evasion round, 16 findings got through a signature WAF, 16 again when Red slowed down and encoded its payloads, and 9 after Blue's virtual patches. AI cost: 15 calls and 4,871 tokens per loop, USD 0 on the local engine, about USD 0.055 at external prices.

**Quality**: 147 automated tests. CI runs them on Linux and Windows, scans for secrets, builds the image and drives the full loop across the four containers.

## Inside the console

| Mission control | Red: a proven chain |
|---|---|
| ![Mission control](docs/img/02-mission-control.png) | ![Attack chain](docs/img/06-red-chain.png) |

| Blue: why the alert fired | GRC: conflicting obligations |
|---|---|
| ![SHAP explanation](docs/img/18-blue-xai.png) | ![Conflicts](docs/img/13-grc-conflicts.png) |

| GRC: risk register | One run, one trace |
|---|---|
| ![Risk register](docs/img/14-grc-risk-register.png) | ![Trace timeline](docs/img/03-trace-timeline.png) |

Dark and light themes, UTC everywhere, and every page and tab can be opened by link, for example `http://127.0.0.1:8418/?demo=ciso&theme=dark#/grc?tab=risk`.

## Architecture

- **One codebase, four services.** `grc`, `red`, `blue` and `lab` run from one image and share nothing but the REST contracts and a private network (`172.28.0.0/24`), the only subnet Red's allowlist accepts besides loopback. The single-process layout runs exactly the same code path, over the same REST calls.
- **Standard library only.** HTTP server, router, JSON Schema validator, PDF text reader, logistic regression and exact SHAP are all written here. No third-party package is installed anywhere.
- **SQLite per service**, an append-only hash-chained audit log, and an outbox for peer outages.
- **EVE-NG** is allowed only as the network lab under CNC 411. Everything graded runs from `docker-compose.yml`.

Decisions are recorded in [`docs/architecture/adr`](docs/architecture/adr); more detail is in [`ARCHITECTURE.md`](docs/architecture/ARCHITECTURE.md) and [`CONTRACTS.md`](docs/architecture/CONTRACTS.md).

## Documents

| Folder | Contents |
|---|---|
| [`docs/submission`](docs/submission) | The hand-in set: `Team_Mobius_CNC418_Report`, `_CNC411_Report`, `_CNC419_Report` (8 pages each), the integration appendix, the final frozen SRS and the business model canvas |
| [`docs/study`](docs/study) | The defence pack: a five-page simple explainer, the slide deck, the Docker run guide, the A-to-Z study guide, the question bank, the hand-in checklist and the video recording scripts |
| [`docs/samples`](docs/samples) | Real JSON and SARIF from measured runs |
| [`docs/brand`](docs/brand) | The logo kit |

How each PDF is rebuilt is listed in [`docs/README.md`](docs/README.md).

## Where each deliverable is

| The brief asks for | Where it is |
|---|---|
| Three course reports (8–10 pages) | [`docs/submission`](docs/submission): `Team_Mobius_CNC418_Report.pdf`, `_CNC411_Report.pdf`, `_CNC419_Report.pdf` |
| Bonus integration appendix (2–4 pages) | `docs/submission/Team_Mobius_Integration_Appendix.pdf` |
| Final frozen SRS, business model canvas | `docs/submission/Team_Mobius_SRS_Final.pdf`, `Team_Mobius_Business_Model_Canvas.pdf` |
| OpenAPI 3.0 / JSON Schema contract | [`docs/openapi.json`](docs/openapi.json) with [`mobius/core/schemas`](mobius/core/schemas); self-contained copy `docs/submission/Team_Mobius_OpenAPI.json` (a test keeps it in sync) |
| Dockerfile, docker-compose.yml | [`Dockerfile`](Dockerfile), [`docker-compose.yml`](docker-compose.yml) (four services), plus standalone and all-in-one layouts |
| `.env.example`, no secrets | [`.env.example`](.env.example); gitleaks runs on every push |
| Seed / synthetic datasets | [`mobius/data/company.json`](mobius/data/company.json) (synthetic enterprise), `mobius/data/samples/` (sample regulation), lab log simulator in `mobius/lab` |
| Mock peer-course JSON payloads | [`mobius/fixtures`](mobius/fixtures): asset profiles (API-01), findings (API-03), incidents (API-04) for standalone mode |
| Sample JSON / SARIF artifacts | [`docs/samples`](docs/samples) |
| n8n workflow JSONs | Not used: the SOAR engine and the integration bus are built into the services (`mobius/blue/soar.py`, `mobius/core`), so there is no n8n export |
| Setup commands | [Run it](#run-it) above; the defence-laptop guide is `docs/study/3-Run-With-Docker.txt` |

## Repository map

```
mobius.py              command line: serve, demo, chaos, test, reset
mobius/
  core/                store, contracts and schemas, auth, audit, AI router, peer client
  api/                 HTTP server, router, route files
  red/                 transport, recon, payloads, verifiers, chain planner, agent, SARIF
  blue/                parsers, features, model, rules, SOAR, engine
  grc/                 knowledge base, PDF reader, ingestion, mapping, risk, treatment, resilience, governance
  purple/              closed loop, evasion round, chaos suite, FinOps
  lab/                 vulnerable shop, chatbot, mobile API, perimeter, device simulators, log simulator
  web/                 the console (plain JavaScript and CSS)
  data/ fixtures/      synthetic company, demo users, traceability, sample regulation, mock peer JSON
tests/                 147 tests
tools/                 smoke tests, screenshots, PDF builders, brand kit, video pipeline
docs/                  submission, study pack, samples, decisions, brand, screenshots
```

## Limits

- The lab is a simulation. Firewalls, switches, hosts and Active Directory are small programs that accept the same commands and write the same log formats as the real products.
- The behaviour model is trained on the lab's own simulated logs; its numbers describe this lab, not a production network.
- The default AI is a deterministic local engine. The Ollama and Anthropic adapters work with fallback but were not run against live services during development.
- Regulation texts are short summaries written for this project, with clause numbers kept. They are not the official texts and not legal advice.
- Red is locked in code to loopback and one lab subnet. It is a teaching tool for an authorised lab, not a scanner.
- Docker is verified in GitHub Actions, not on the development laptop.

## Team

**Team Mobius**: Mustafa Ahmed Gomaa (Red, GRC, console) and Omar Mohamed Ali (Blue, integration). Fall 2026, supervised by Dr. Hataba. All organisations, people, assets and incidents in the lab are fictional.
