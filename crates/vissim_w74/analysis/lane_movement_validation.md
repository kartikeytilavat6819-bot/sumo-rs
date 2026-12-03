# Lane-movement validation

`road.lane_movements` already exists in `tools/sumo_bridge/scenario.py` (`connections_xml`), so this ran
through the bridge compiler and netconvert 1.28.0, not raw netconvert.

Network: `samples/ma-intersection.json` (four arms, two lanes each, sample signals), with
`lane_movements = {west_in, east_in, north_in, south_in: ["left", "through"]}`. Lane 0 (rightmost) is
left-only and lane 1 is through on every arm.

## Emitted connections (connections.con.xml)

```
<connection from="west_in" to="north_out" fromLane="0" toLane="1"/>
<connection from="west_in" to="east_out"  fromLane="1" toLane="1"/>
<connection from="east_in" to="south_out" fromLane="0" toLane="1"/>
<connection from="east_in" to="west_out"  fromLane="1" toLane="1"/>
<connection from="north_in" to="east_out" fromLane="0" toLane="1"/>
<connection from="north_in" to="south_out" fromLane="1" toLane="1"/>
<connection from="south_in" to="west_out" fromLane="0" toLane="1"/>
<connection from="south_in" to="north_out" fromLane="1" toLane="1"/>
```

## Static check (compiled net.xml, `west_in`)

```
west_in -> north_out  fromLane 0 -> toLane 1  via :center_6_0  dir l
west_in -> east_out   fromLane 1 -> toLane 1  via :center_7_0  dir s
```

There is no `west_in` lane 0 -> `east_out` connection. Only lane 1 connects through.

## Runtime check (sumo, fcd lane sequence per vehicle)

All vehicles have lane-change strategy/speed-gain off.

| veh | route | depart lane | lanes traversed |
|---|---|---|---|
| A | west_in -> east_out (through) | 0 (left-only) | west_in_0 > west_in_1 > :center_7_0 > east_out_1 |
| B | west_in -> north_out (left) | 0 | west_in_0 > :center_6_0 > :center_11_0 > north_out_1 |
| C | west_in -> east_out (through) | 1 | west_in_1 > :center_7_0 > east_out_1 |
| D | south_in -> north_out (through) | 1 | south_in_1 > :center_5_0 > north_out_1 |
| E | south_in -> west_out (left) | 0 | south_in_0 > :center_10_0 > west_out_1 |
| F | south_in -> north_out (through) | 0 | south_in_0 > south_in_1 > :center_5_0 > north_out_1 |

## Verdict

- Forbidden movement: A and F depart on a left-only lane with a through route. Neither crosses the
  junction from lane 0. Both are forced onto lane 1 before the junction, and no through internal lane is
  ever entered from lane 0.
- Positive case: C and D discharge through traffic from the through lane (A and F also do, after moving
  over). B and E take the left movement from lane 0.
- All six vehicles arrive, so the test does not pass by forbidding everything.
