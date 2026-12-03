# VISSIM → SUMO comparison pipeline

Project1 is in imperial units. Import geometry correctly and use a lane-speed
cap matching its 48–58 km/h desired-speed distributions.

```powershell
# 1-2. Import the network, generate SUMO routes/flows (cars, PT buses with their stops, VISSIM W74 mode on)
#      and split the PASSIVE-conflict junction into connector edges c<from>_<to> that meet at small merge
#      junctions (nobody yields, merge foes only), so connector queues stand side by side as in VISSIM.
#      .inpx geometry is metres (unitLenShort="FEET" is only VISSIM's display unit), as netconvert reads it.
python tools\vissim\build_scenario.py --netconvert C:\Users\karti\sumo-rs-target\debug\netconvert.exe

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
