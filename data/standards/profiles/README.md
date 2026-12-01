# US state standards-profile registry (P07)

Scaffold for the nationwide half of the standards rule system: one record per US state and
DC saying **which official documents a state's rules should cite**. It is a source registry,
not a compliance claim and not an adoption map.

- `registry.json` — 51 records, data only.
- `schema.json` — JSON Schema (2020-12) contract for the file.
- `report.py` — schema + cross-record validation and the research backlog report, standard
  library only.

## What a record means

| Field | Meaning |
|---|---|
| `profile_id` | `us-` + lowercase state code, e.g. `us-ma`. |
| `state`, `state_code` | Name and USPS code. |
| `federal_mutcd_edition` | The federal MUTCD edition the state's own manual or supplement implements, quoted from the state document. `null` when unverified — never inferred. |
| `state_supplement_url` | The state's official MUTCD supplement / amendments page (state code, DOT, or state MUTCD page). |
| `dot_design_manual_url` | The state DOT design manual or design-controls chapter. |
| `transit_agency_source` | `{agency, url}` for the state's main transit agency design/stop guide. |
| `effective_date` | ISO date the cited supplement or amendment took effect. `null` if the document only names a month or the date is unverified. |
| `verification_status` | See below. |
| `reviewer` | Named human who opened the sources in a browser. `null` = nobody signed off. |
| `last_checked` | ISO date of that human check. |
| `notes` | Provenance, open questions, automated-check results. Required for `recorded_unchecked`. |

### Verification status

| Status | Requires |
|---|---|
| `unverified` | All sources `null`; no edition, effective date, reviewer, or check date. The default. |
| `recorded_unchecked` | At least one source URL, plus `notes` explaining who recorded it and what is still unconfirmed. A machine HTTP check may be quoted in `notes` but does not upgrade the status. |
| `verified` | All three sources plus a named `reviewer` and `last_checked`. Re-check after the policy's `staleness_days` (180). |

### Hard rules encoded in the validator

- Exactly the 50 states + DC, unique, sorted by state name.
- No record may assert a federal edition, effective date, reviewer, or sources while it is
  `unverified`.
- `verified` requires a human reviewer; automated checks never count.
- Dates must be real calendar dates and must not be in the future.
- Unknown fields are rejected, so an adoption claim cannot be smuggled in as a new key.

## Do not use the FHWA 2009 MUTCD adoption map for current status

The commonly cited FHWA "MUTCD 2009 Edition adopted by state" map is stale. A state's
current supplement, the edition it implements, and its effective date are recorded here only
from the state's own official publication, read by a named reviewer. Secondary summaries,
vendor pages, and the 2009 map are not acceptable evidence. Where a value is unknown it stays
`null`; that is the honest state of the scaffold, not a gap to fill by guessing.

## Usage

```sh
python data/standards/profiles/report.py            # status report and work queue
python data/standards/profiles/report.py --check    # exit 1 on any validation error (CI gate)
python data/standards/profiles/report.py --self-test
```

`--today YYYY-MM-DD` overrides the date used for future-date and staleness checks.

## Adding or verifying a state

1. Open the state's official pages in a browser and copy the exact URLs. Accepted hosts: the
   state's `.gov`/`.us` sites, its DOT, its state MUTCD page, its transit authority.
2. Fill `federal_mutcd_edition` only with wording from the state document (for example
   `"MUTCD 11th Edition (2023), as amended"`), and set `effective_date` only if the document
   dates it.
3. Set `verification_status` to `verified`, add your name in `reviewer` and today in
   `last_checked`, then run `report.py --check`.
4. If you only re-recorded URLs from elsewhere, use `recorded_unchecked` and say so in `notes`.

## Current state of the data (2026-11-30)

`federal_baseline` is the FHWA page for the 11th Edition with Revision 1 (December 2025),
retrieved live (HTTP 200) on 2026-11-30.

Only Massachusetts has sources recorded, and only as `recorded_unchecked`: its URLs come from
the P07 coordination index, the MBTA guide was fetched live, and the mass.gov pages reject
non-browser clients (HTTP 403), so no human has signed off. Every other jurisdiction is
`unverified`. This is deliberate: the scaffold exists so the 51 × 5 lookups are tracked
instead of invented.
