<p align="center">
  <img src="docs/brand/readme-banner.gif" alt="Mobius: Red, Blue and GRC as one closed loop" width="100%">
</p>

<p align="center">
  <a href="https://github.com/lumidren/mobius/actions/workflows/ci.yml"><img src="https://github.com/lumidren/mobius/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/python-3.12-4f54e0" alt="Python 3.12">
  <img src="https://img.shields.io/badge/core-Rust%20%C2%B7%200%20unsafe-4f54e0" alt="Rust core, no unsafe code">
  <img src="https://img.shields.io/badge/dependencies-0-4f54e0" alt="zero dependencies">
  <img src="https://img.shields.io/badge/tests-147-4f54e0" alt="147 tests">
  <img src="https://img.shields.io/badge/SRS%20features-59%2F59-4f54e0" alt="59 of 59 SRS features">
  <img src="https://img.shields.io/badge/deploy-docker%20compose-4f54e0" alt="docker compose">
</p>

<p align="center">
  <a href="#run-it">Run it</a> ·
  <a href="#one-exercise-end-to-end">The loop</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#inside-the-console">Screens</a> ·
  <a href="#measured-results">Results</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#where-each-deliverable-is">Deliverables</a>
</p>

---

**Red, Blue and GRC working as one loop, with proof at every step.** Most organisations run them as three teams that hand each other PDFs. Mobius joins them into one loop: GRC says which systems matter most, Red attacks those and reports only what it can prove, Blue detects the attack, explains the alert and contains it, and GRC recalculates risk, in money, from what really happened. That new risk decides what the next exercise targets.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-mission-control.png"><img src="docs/img/02-mission-control.png" alt="Mission control after one closed loop: 25 verified findings, 11 validated patches, attacker blocked" width="100%"></picture></p>

<table align="center">
  <tr>
    <td align="center"><b>25 of 35</b><br>guesses proven; the other 10 discarded</td>
    <td align="center"><b>0</b><br>findings exported without proof</td>
    <td align="center"><b>0.979</b><br>detector F1 on 433 held-out windows</td>
    <td align="center"><b>11</b><br>patches validated by replaying the attack</td>
    <td align="center"><b>21.7 → 34.6 → 21.5</b><br>mean residual risk: before, after Red, after Blue</td>
  </tr>
</table>

<p align="center"><sub>One run against the payments portal; the F1 is from the labelled test set. The lab, its logs and its data are synthetic. <a href="#measured-results">All results</a> · <a href="#limits">Limits</a></sub></p>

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

Settings are environment variables; [`.env.example`](.env.example) lists every one with its default and no secrets. Demo personas sign in with one click; their details are in `mobius/data/demo_users.json`.

</details>

## One exercise, end to end

Press **Run the closed loop** in Mission control, or run `py mobius.py demo`. Every hand-over between teams (API-01 to API-04) is a real, schema-checked call, and one run ID joins all of it, from the asset to the after-action review.

```mermaid
sequenceDiagram
    autonumber
    participant G as GRC
    participant R as Red
    participant L as Lab
    participant B as Blue
    G->>R: API-01 which assets matter, and how much
    G->>B: API-01 the same profiles
    R->>L: API-02 attack traffic, tagged with the run ID
    L-->>R: proof, or the guess is discarded
    R->>G: API-03 verified findings
    Note over G: residual risk rises to 34.6
    L->>B: raw firewall and web logs
    Note over B: detect, explain, check the guardrails
    B->>L: contain, then patch and replay Red's attack
    B->>G: API-04 incident, containment and timings
    Note over G: residual risk falls to 21.5, review drafted
```

## How it works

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

What happens when a call goes wrong:

| Situation | What Mobius does |
|---|---|
| Invalid input | HTTP 422, and nothing is stored |
| Same message twice | Accepted once (idempotency key) |
| Same key, different content | HTTP 409 |
| Peer is down | The message waits in an outbox and is replayed later |
| Unknown caller | Refused: services sign their calls with HMAC tokens |
| Someone edits history | The audit log is hash-chained, and the database refuses changes to it |

**Three design rules hold everything together:**

- **No proof, no finding.** A real headless browser runs the script and calls back, an out-of-band listener receives the request, the database returns a computed marker, or a timing difference passes a statistical test. A guess without proof is discarded and listed with the reason.
- **The model cannot cheat.** Blue's features come from an allow-listed view of each event. The exercise run ID is not on the list, and a test checks that feature vectors are identical with and without it.
- **A language model never decides.** Every AI task has a deterministic fallback. The default provider is a local engine that needs no network. Ollama and Anthropic adapters can be switched on in Admin.

## Inside the console

| Red: a proven four-step chain | Blue: why the alert fired |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-red-chain.png"><img src="docs/img/06-red-chain.png" alt="A proven attack chain, step by step"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-blue-xai.png"><img src="docs/img/18-blue-xai.png" alt="Exact feature contributions behind one alert"></picture> |

| GRC: two laws that collide | GRC: the live risk register |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-grc-conflicts.png"><img src="docs/img/13-grc-conflicts.png" alt="PCI-DSS retention against GDPR erasure, side by side"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-grc-risk-register.png"><img src="docs/img/14-grc-risk-register.png" alt="Risk register with the inherent risk matrix"></picture> |

| One run, one trace | Red: the findings of a campaign |
|---|---|
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-trace-timeline.png"><img src="docs/img/03-trace-timeline.png" alt="106 trace entries joined by one run ID"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/img/dark-red-findings.png"><img src="docs/img/05-red-findings.png" alt="Verified findings by severity and proof method"></picture> |

- Dark and light themes; the pictures above follow your GitHub theme.
- Fits phone screens and supports the keyboard. Tables sort and filter; resets and breach declarations ask for confirmation first.
- Every tab has its own link, for example `http://127.0.0.1:8418/?demo=ciso&theme=dark#/grc?tab=risk`.
- No framework and no build step: plain JavaScript modules, served exactly as they are in the repository.

## Measured results

Everything here comes from runs of this code on 23 December 2026; nothing is estimated. A clean rerun of the loop on 28 December gave the same findings, risk values and trace length. Raw captures are in [`docs/samples`](docs/samples).

### Red: what was proven

| Target | Verified | Discarded | Chains | Unverified exported | Time |
|---|---:|---:|---:|---:|---:|
| Payments portal (web) | 25 | 10 | 4 | 0 | 18 s |
| Support chatbot (LLM) | 5 | 0 | 1 | 0 | 5 s |
| Mobile banking API | 6 | 2 | 1 | 0 | 1 s |

| Worst chains | CVSS |
|---|---:|
| Forged admin token on the mobile API | 9.8 |
| Administrator session takeover, four proven steps | 9.3 |
| Admin console reached with a leaked key | 9.1 |

On two "unseen" builds, with different routes and parameter names, the same agent proved 22 and 20 findings.

### Blue: what was detected

| Test | Result |
|---|---|
| 433 held-out labelled windows | 228 true positives, 195 true negatives, **1** false alarm, **9** missed |
| Precision · recall · F1 · AUC | 0.996 · 0.962 · **0.979** · 0.993 |
| Eight stealth variants the model never saw | 160 of 160 windows alerted or escalated to a human |
| Virtual patches | 11 validated: Red's attack gets 200 before and 403 after, normal traffic still gets 200 |

### GRC: what it means in money

| Question | Answer |
|---|---|
| Mean residual risk: before → after Red's proof → after Blue's response | 21.7 → 34.6 → **21.5** |
| Best use of a USD 250,000 budget | A USD 242,000 portfolio |
| Expected yearly loss with it | USD 2.48 M → **USD 1.03 M** (58.5 % less) |
| Return on security investment | 4.99 |
| How it was found | Exact branch and bound: 635 nodes explored out of 16,384 combinations |

### Red against Blue: the evasion round

| Round | Red's findings | WAF blocks | Blue detected it |
|---|---:|---:|---|
| 1. Plain attack against a signature WAF | 16 | 26 | yes |
| 2. Red slows down and encodes its payloads | 16 | 15 | yes |
| 3. Same attack after Blue's virtual patches | **9** | 38 | yes |

### The platform itself

| Check | Result |
|---|---|
| Fault injection: duplicates, conflicts, bad JSON, wrong order, peer outage, AI timeout | 13 of 13 pass |
| Trace of one exercise | 106 entries joined by one run ID |
| AI use per loop | 15 calls, 4,871 tokens: USD 0 on the local engine, about USD 0.055 at external prices |
| Automated tests | 147, on Linux and Windows |
| CI on every push | Tests, secret scan, image build, and the full loop across the four containers |

## Architecture

<p align="center"><img src="docs/img/architecture.png" alt="Architecture: Red, GRC and Blue services, the API gateway and the isolated lab" width="100%"></p>

- **One codebase, four services.** `grc`, `red`, `blue` and `lab` run from one image and share nothing but the REST contracts and a private network (`172.28.0.0/24`), the only subnet Red's allowlist accepts besides loopback. The single-process layout runs exactly the same code path, over the same REST calls.
- **Standard library only.** HTTP server, router, JSON Schema validator, PDF text reader, logistic regression and exact SHAP are all written here. No third-party package is installed anywhere.
- **SQLite per service**, an append-only hash-chained audit log, and an outbox for peer outages.
- **EVE-NG** is allowed only as the network lab under CNC 411. Everything graded runs from `docker-compose.yml`.

### The Rust core

Every path that reads attacker-controlled input runs in [`core/`](core): safe, dependency-free Rust (`#![forbid(unsafe_code)]`), in its own process, so a fault there can never take the platform down.

| Path | What the core adds |
|---|---|
| **HTTP front door** on the console port | Strict request parsing: no request smuggling (`Transfer-Encoding`, conflicting `Content-Length`, folded headers are refused), header, body and connection limits, slowloris timeouts. Static files served directly; the Python API moves behind it on a private loopback port |
| **Five log parsers** (FortiGate, Cisco, Windows, Linux, nginx) | Every event passes through here, on a regex engine with Python `re` semantics that runs in linear time |
| **Ten correlation rules** of the SOC | Same hits, same evidence, same explanation text |
| **WAF signatures and virtual patches** | ReDoS-proof: `^(a+)+$` against 20,000 `a`s and a `!` returns at once |
| **PDF reader** for uploaded regulations | A zip-bomb budget (64 MiB per stream, 256 MiB per file) and linear object discovery |

**Same answers, proven.** The core either returns exactly what Python would, or hands the input back to Python. CI runs, on every push:

| Check | Result |
|---|---|
| Log lines fuzzed against the Python parsers | 528,027, 0 mismatches |
| Rule windows (real and mutated) against the Python rules | 1,881, 0 mismatches |
| PDFs against the Python reader: 608 real files, their mutants, a zip bomb, deep page trees | 1,824 documents, 22,968 pages, 0 mismatches |
| Detection model trained through the core | Same dataset hash, same F1 0.9785, precision 0.9956, recall 0.962, AUC 0.9925 |
| Platform tests with the core and the gateway on | 147 of 147 |
| In-core fuzzing (regex engines agree, no input can panic a parser, the HTTP reader, the PDF reader or the protocol) | 2 million inputs |
| Miri (undefined-behaviour checker), clippy with warnings as errors, SBOM with 0 third-party components | clean |

**Faster.** Log parsing about 1.2x end to end and 2 to 3.5x inside the core, model training 1.24x, PDF reading about 6x (`py tools/core_bench.py`, `tools/core_pdf_diff.py`).

```bash
cargo build --release --manifest-path core/Cargo.toml     # then py mobius.py uses the core automatically
MOBIUS_NATIVE=0 py mobius.py                              # Python only; MOBIUS_GATEWAY=0 keeps the core but not the gateway
py tools/core_diff.py && py tools/core_pdf_diff.py docs   # differential fuzzing: both must print 0 mismatches
```

The Docker image builds the core in a first stage, so the containers run it too.

Decisions are recorded in [`docs/architecture/adr`](docs/architecture/adr); more detail is in [`ARCHITECTURE.md`](docs/architecture/ARCHITECTURE.md) and [`CONTRACTS.md`](docs/architecture/CONTRACTS.md).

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
| Setup commands | [Run it](#run-it) above |

The [submission index](docs/submission/Team_Mobius_Submission_Index.pdf) lists the hand-in set on one page. [`docs/README.md`](docs/README.md) maps the folder and says how each PDF is rebuilt.

## Repository map

```
mobius.py              command line: serve, demo, chaos, test, reset
core/                  Rust core: HTTP gateway, regex engine, log parsers, rules, WAF, PDF reader, fuzz tests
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
tools/                 smoke tests, core differential fuzzing and benchmark, screenshots, PDF builders, brand kit
docs/                  submission, samples, decisions, brand, screenshots
```

## Limits

- The lab is a simulation. Firewalls, switches, hosts and Active Directory are small programs that accept the same commands and write the same log formats as the real products.
- The behaviour model is trained on the lab's own simulated logs; its numbers describe this lab, not a production network.
- The default AI is a deterministic local engine. The Ollama and Anthropic adapters work with fallback but were not run against live services during development.
- Regulation texts are short summaries written for this project, with clause numbers kept. They are not the official texts and not legal advice.
- Red is locked in code to loopback and one lab subnet. It is a teaching tool for an authorised lab, not a scanner.
- Docker is verified in GitHub Actions, not on the development laptop.

## Team

**Team Mobius**: Mustafa Ahmed Gomaa and Omar Mohamed Ali, who built every part together. Fall 2026, supervised by Dr. Hataba. All organisations, people, assets and incidents in the lab are fictional.
