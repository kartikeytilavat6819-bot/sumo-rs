"""Self-check for the synthetic load and stats helpers: python perf/test_bench.py"""
import bench

NET = """<net><edge id="e1"><lane id="e1_0" shape="0,0 0,100"/></edge>
<edge id=":j" function="internal"><lane id=":j_0" shape="0,0 1,1"/></edge>
<tlLogic id="j"><phase duration="30" state="GGr" name="ns"/><phase duration="5" state="yyr"/></tlLogic></net>"""

f = bench.synthetic_frames(NET, 4, seconds=32, step_ms=1000)
v = f[0]["vehicles"]
assert [x["y"] for x in v] == [0, 25, 50, 75] and v[0]["angleDeg"] == 0, v  # evenly spaced, heading north
assert all(x["laneId"] == "e1_0" for x in v)  # internal lanes skipped
assert f[1]["vehicles"][0]["y"] == 8  # 8 m/s
assert f[0]["trafficLights"][0]["state"] == "GGr" and f[31]["trafficLights"][0]["state"] == "yyr"
assert bench.pct([1, 2, 3, 4, 5], 50) == 3 and bench.pct([], 95) == 0
s = bench.summarize({"frames": [i * 1000 / 60 for i in range(61)], "draws": 610, "longTasks": [], "events": []}, 60)
assert s["fps"] == 60 and s["draw_calls_per_frame"] == 10 and s["pass"]
print("ok")
