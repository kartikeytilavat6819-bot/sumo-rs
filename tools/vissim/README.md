# VISSIM → SUMO comparison pipeline

Project1 is in imperial units. Import geometry correctly and use a lane-speed
cap matching its 48–58 km/h desired-speed distributions.

```powershell
# 1. Import the network (feet -> metres happens in the importer)
netconvert --vissim-file D:\PROJECT1VISSIM\Project1.inpx `
  --output-file C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo\Project1.net.xml `
  --ignore-errors --vissim.default-speed 58

# 2. Generate SUMO routes/flows (cars, PT buses with their stops) with the VISSIM W74 mode enabled
python tools\vissim\build_scenario.py

# 2b. All VISSIM conflict areas are PASSIVE (nobody yields): make the merge/crossing junctions unregulated
cd C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo
netconvert -s Project1.net.xml -n Project1_passive.nod.xml -o Project1.net.xml

# 3. Run the Rust SUMO engine
sumo -c C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo\Project1.sumocfg `
  --no-step-log --fcd-output.period 0.1

# 4. Compare with the VISSIM oracle
python tools\vissim\compare_scenario.py `
  --vissim-csv C:\Users\karti\AppData\Local\Temp\opencode\vissim_ref_60_nosig.csv `
  --sumo-fcd C:\Users\karti\AppData\Local\Temp\opencode\project1_sumo\fcd.xml
```

The oracle is produced with signal controllers disabled because Project1's VAP
controller crashes under headless COM.

Current comparison is approximate: routes and demand are reconstructed from
`.inpx`, and insertion randomness differs. Use it for calibration trends, not
bit-identical trajectory matching.
