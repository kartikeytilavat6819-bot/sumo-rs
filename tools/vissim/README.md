# VISSIM reference oracle and importer notes

`oracle.py` records VISSIM's own vehicle states so the Rust driver model can be
calibrated against them. The importer side lives in
`crates/sumo_core/src/netimport/vissim/ni_importer_vissim.rs`.

## Running the oracle

Requirements: Windows, VISSIM installed (default ProgID `Vissim.Vissim.25`), and
the `pywin32` package (`pip install pywin32`).

```
python tools/vissim/oracle.py --inpx D:\PROJECT1VISSIM\Project1.inpx \
    --out ref.csv --seconds 300 --seed 1 --disable-signal-controllers
```

Output columns: `t,No,Link,VehType,Lane,Pos,Speed,Acceleration` — one row per
vehicle per simulation step. `Link` is the first component of the VISSIM lane
string (`"link-lane"`). The script writes nothing else and needs no network
licence beyond the local VISSIM install.

## Unit scaling (oracle)

- Values are written exactly as VISSIM reports them; the script performs **no**
  unit conversion. The VISSIM project must use metric units (m, m/s) or the CSV
  will not match SUMO's SI values. Check *Network Settings > Units* in VISSIM
  before using a reference file.
- `--simres` is steps per simulated second (default 10, matching the project's
  VAP controllers). `t = (step + 1) / simres`, so the first row is at
  `1 / simres`, not 0.
- `--seed` fixes `RandSeed`; `--disable-signal-controllers` deactivates every
  signal controller so VAP/DDE controllers do not make the run unstable.

## Connector fallback (importer)

VISSIM `.inpx` files store `<fromLinkEndPt>`/`<toLinkEndPt>` with a `link`
attribute but no `lane` attribute; lane membership lives separately in
`fromLanes`/`toLanes`. The older VISSIM XML used `lane="<link> <lane>"`.

`ni_importer_vissim.rs` therefore uses the `lane` attribute when present and,
when it is missing, falls back to `link` with lane **1** (VISSIM lane numbers are
1-based; the importer subtracts 1 afterwards). Regression tests:
`cargo test -p sumo_core vissim_streckendefinition`.

### Limits

- The fallback always picks lane 1. Multi-lane connectors whose actual lane sets
  are only in `fromLanes`/`toLanes` are imported as single-lane connections.
- A malformed `lane`/`link` value panics (`assert!`) instead of returning a
  `ProcessError`; the importer reports no recoverable error for such input.
- Connector geometry still comes from `linkPolyPts`; a connector with no
  polyline points yields zero length.

## Route generation (importer)

`vehicleRouteStatic` / `vehicleRoutingDecisionStatic` data is parsed into
`myElemData` (`startLink`, `startPos`, `destLink`, `destPos`, `id`) but nothing
consumes it. No SUMO routes, flows or vehicles are generated from VISSIM demand;
the importer produces the link network only. The legacy `routenentscheidung`
section is likewise read and discarded. Demand has to be added separately
(e.g. with `--additional-files` or a scenario file).

`NIVissimSingleTypeParser_Routenentscheidungsdefinition::parse` also stops at
end of file where the C++ loop would spin forever.
