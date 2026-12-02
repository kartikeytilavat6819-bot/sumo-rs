# Decompiling the DLLs VISSIM actually runs

## Why this exists

The Rust port was translated from **PTV VISSIM 2027** binaries, but the machine runs **PTV Vissim 2025
SP11**. The version resources prove it:

| DLL | installed (runs) | decompiled (ported from) | same? |
|---|---|---|---|
| `Simulation.dll` | 2025.0.11.0 | 2027.0.0.0 | no |
| `Network.dll` | 2025.0.11.0 | 2027.0.0.0 | no |
| `PedestrianModel.dll` | 2025.0.11.0 | 2027.0.0.0 | no |
| `VAnm.dll` | 2025 (2,340,352 B) | 2027 (2,553,344 B) | no |
| `vap216.dll` | 2025.2.0.0 | 2025.2.0.0 | **yes** |
| `MathBase.dll` | 2025.0.11.0 | 2025.0.11.0 | **yes** |
| `Utilities.dll` | 2025.0.11.0 | 2025.0.11.0 | **yes** |
| `rbc_controller_ptv.dll` | 2025.0.11.0 | 2025.0.11.0 | **yes** |

The parts that agree with VISSIM (VAP) are the byte-identical ones. The parts that do not (W74
car-following, pedestrians, network geometry) were ported from 2027. This directory fixes that.

## What to copy to the VM

From `C:\Program Files\PTV Vision\PTV Vissim 2025\Exe\`:

| file | bytes | sha256 |
|---|---:|---|
| `PedestrianModel.dll` | 284,672 | `b9d1b62306f873566c5c18be2623e1dc52fc157aab2d4a69699666d67d50866b` |
| `Simulation.dll` | 6,679,552 | `6b034b4ae483e1a1855f9921d807450b858658084558a96911ac5e7ed3b506e1` |
| `Network.dll` | 28,666,880 | `294ca2c60d28346eb7ab365f384be990552613bb8c16fea4d9295e004553673c` |
| `vap216.dll` (control) | 619,008 | `03ead2d7468f8d68dcc6cba99256672df62fbf8f7906c6a8a7d2c622b3d4caf4` |

`vap216.dll` is the control: it is known-good, so if the pipeline produces a sensible export for it, the
pipeline works. Verify the hashes after copying — a truncated or substituted file silently ruins the run.

## Setup on the VM

1. Ghidra **12.1.4** (same version as the existing decompiles, so the output matches):
   `https://github.com/NationalSecurityAgency/ghidra/releases` → unpack to `/opt/ghidra`.
2. JDK 21+. Ghidra 12 ships with a launcher that finds one.
3. Give the JVM real memory. Edit `$GHIDRA_HOME/support/launch.properties` and set, for a 32 GB box:

   ```
   VMARGS=-Xmx24G
   ```

   For `Network.dll` (28 MB) do not go below `-Xmx16G`.
4. `analyzeHeadless` needs a writable project dir; the script uses `mktemp -d`.

## Run

```bash
chmod +x tools/decomp/run_decompile.sh

# small ones first - they finish in minutes and prove the pipeline
GHIDRA_HOME=/opt/ghidra tools/decomp/run_decompile.sh ~/decomp out/vap216.dll
GHIDRA_HOME=/opt/ghidra tools/decomp/run_decompile.sh ~/decomp out/PedestrianModel.dll

# then the car-following core
GHIDRA_HOME=/opt/ghidra tools/decomp/run_decompile.sh ~/decomp out/Simulation.dll

# Network.dll last - it is the slow one, tens of minutes even on a big box
GHIDRA_HOME=/opt/ghidra tools/decomp/run_decompile.sh ~/decomp out/Network.dll
```

Output layout matches what the repo already reads:

```
<out_root>/<DLL>/decompile-index.json
<out_root>/<DLL>/functions/0x180001020.c
```

## Ship it back

```bash
tar czf decomp-2025.tar.gz -C <out_root> .
```

Copy to `D:\ptv-re\decomp\2025\` on the local machine and unpack. The analysis agents then read it exactly
like `D:\ptv-re\decomp\Simulation\`.

## Doing the minimum

`Network.dll` is the expensive one and the least urgent. The high-value pair is **`PedestrianModel.dll`**
(285 KB, explains the pedestrian divergence) and **`Simulation.dll`** (explains the 7.25 mph car-following
error). If the VM is expensive, run those two and stop.

We do not need every function either: `tools/decomp/export_decompile.py` exports all of them, but the agents
only consume the ones the crate ports. Analysing the binary is the unavoidable cost; reading the output is
not.

## Legal note

These are licensed PTV binaries. Copying them to a VM is your licensing decision, not a technical one.
