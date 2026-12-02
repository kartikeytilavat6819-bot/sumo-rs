# SUMOLab browser UI: full review, mockup critique and redesign spec

Reviewer: Mara Lindqvist (persona v6). Mode: **Full review + mockup critique**, as the brief asks.
Date: 2026-12-01. I did not click "Use this run as baseline", "Reset" or "Reconnect", and I saved nothing.

**Anchor task.** A planner opens Massachusetts Ave × Broadway. They add a bus lane. They want to know whether bus delay drops against a frozen baseline, what it costs general traffic, and whether any Massachusetts standard result changes.

**What I looked at**

| Ref | What | Source |
|---|---|---|
| S1 | Product UI, live 58-step run (supplied) | `docs/product/web-ui-live.png` |
| S2 | Product UI, disconnected empty state (supplied) | `docs/product/web-ui-mockup.png` |
| S3 | 3D cross-section prototype (supplied) | `docs/product/road3d-live.png` |
| L1 | `http://127.0.0.1:5173` at 1440×1000 and 390×844, Chromium (Playwright 1.63), Geometry, Demand and Standards tabs, print emulation | my captures |
| L2 | `http://127.0.0.1:5174` at 1440×1000 and 390×844 | my captures |

At my visit, L1 was **connected with 1 recorded step** (header: "Connected · 1 steps"). The maximum queue showed 0.0 and the other four metrics showed n/a. S1 shows 58 steps. Where the two disagree, I name which one I mean. I opened one intersection only, so **every finding has been seen on one scenario.** None is confirmed across scenarios.

Evidence tags: **Seen** (named screenshot), **Measured** (DOM or script, with the number), **Read** (page text), **Inferred** (my reasoning). Confidence: **confirmed**, **probable** or **hypothesis**. I am an expert reviewer, not user research. Treat the friendliness findings as hypotheses until the test plan in section 9 has run.

---

## 1. First reaction and the five-question verdict

I gave the top screen of S1 (1440×1000) the five-second test. A stranger learns "a road, some sliders, some cards". The largest object is a grey diagonal slab. That slab answers no question on the task. The numbers that matter start at about y = 840 px, at the fold. They are five identically weighted cards, and four of them have no baseline to compare against.

| Question | Top screen today (S1, L1) | What limits it | What would change it |
|---|---|---|---|
| 1. What is the answer? (did my edit help?) | **No.** The page has no answer to give. No baseline exists, and editing does not rerun. Average delay reads 1.2 s/veh with n=3 (S1). | The edit → run → compare loop does not exist. "Nothing here is sent to the bridge in this build" (L1, Demand tab). | A results header with a baseline and experiment comparison, and one generated sentence. |
| 2. What limits it? (which approach or queue binds) | **No.** There are no approaches, no queues drawn, and the chip says "No signal data". | The scene is one straight link, not an intersection. | Draw the queues in the 3D view and name the worst approach. |
| 3. What could change it? | **Partly.** "No re-simulation, no compliance determination" is present, but in 9 px grey type at the bottom (Measured: 9 px, 2.43:1). | Caveats are at the bottom and in the smallest type. | One caveat strip beside the result. |
| 4. Why should I trust it? | **Raw material exists.** "58 steps · seed 42 · scenario 0d70f5f298be · 100 ms steps · recording" (S1). | It is written in developer terms at 9 px. | A provenance line in plain words, with the hash one layer down. |
| 5. What do I do next? | **No.** There is no Run control. The only forward action is "Use this run as baseline". | The run request does not exist yet. | One primary button whose label states the state: "Run experiment", "Running 34%", "Results current". |

**Verdict:** Not scannable in 5 seconds today. The top screen answers none of questions 1 to 3. The single change that would move it most is a results header that compares baseline and experiment and states which design the numbers belong to. That header is the first item in section 10.

---

## 2. What works (keep these in any redesign)

- **Honesty about missing data.** "n/a" with "n=0" (L1), "No baseline captured", and "Not a compliance determination" (L1, Standards) refuse to invent numbers. Keep that refusal; change only its form (F7, F9).
- **Provenance exists.** The seed, scenario hash, step size and step count sit beside the results (S1). Few engineering tools show this much. Keep it, and rewrite it in plain words (F11).
- **Keyboard basics.** I tabbed 29 stops in a sensible order, and every stop showed a 3 px solid focus outline (Measured). The tabs use `role="tab"` with `aria-selected`. The canvas has `role="img"` and a label. Toggles have real `<label>`s.
- **No horizontal scroll at 390 px** on either app (Measured: scrollWidth 390 = viewport).
- **The prototype's strip editor (S3, L2) is the right model for a cross-section.** It is an ordered left → right list. Each row is one element with a type and a width in metres, plus move up, move down and remove. Planners draw street sections this way. Keep it over the product's three sliders (F5).
- **The prototype's 3D road shows the section.** Lane markings, a coloured bike lane, buffers and parking make the edit visible (S3). This is the only 3D view in the product that answers a question ("what does my section look like?").
- **The Average delay card selects the chart.** The pattern (click the number, see its history) is right. The selection cue needs work (F13).
- **The empty state (S2)** says what is missing and why ("Waiting for a SUMO network… Disconnected"). Most empty states don't.

---

## 3. Findings (severity-ranked)

P0 = blocks the main task or hides a decision-changing caveat. P1 = significant friction, or a WCAG A/AA failure on the main path. P2 = polish.

### Blind walkthrough (anchor task, L1 and S1)

1. **Saw** "Bus lane" already switched on in Geometry. **Why I acted:** I wanted to compare runs with the lane off and on. **What happened:** nothing told me whether the current run had used a bus lane. → *hesitation*
2. **Saw** "Lanes per direction 2". I pressed → once on the slider. **What happened:** the value became 3 and "Total road width" went from 23.8 m to 30.6 m. Nothing else on the page changed: not the 3D view, not the metrics, not a "results out of date" cue (Measured: a text diff of the whole page showed only those two lines changing). → *wrong turn*
3. **Looked for** Run. There is none. The Demand tab says "Nothing here is sent to the bridge in this build" and "there is no run request yet." → **stuck**
4. **Saw** "Bus delay n/a, n=0" and "No baseline captured" on every card. I could not answer the task. → **stuck**

### Hierarchy and the edit/run loop

**F1 · P0 · confirmed: editing does nothing, and the page does not say so**
- Evidence: Measured (L1 slider diff above). Read: the Geometry panel says "Design geometry for the next run request", while the Demand tab says "Nothing here is sent to the bridge in this build". Seen in S1 and S2.
- Element: the Geometry panel (right column, S1) and the 3D view and metrics.
- Problem: the panel promises a "next run request" that does not exist. A planner changes the section and reads the old numbers as the new design's. That is the worst trust failure the product can have: a wrong comparison that looks right.
- User effort saved: no false conclusion; no hunting for a Run button (a click-and-guess loop of unknown length).
- Fix (rule): **every result is stamped with the design revision it came from, and an edit marks the results stale at once.**
  - S version: while runs are not wired, label the panel "Design preview: not simulated in this build". Show a disabled "Run experiment" button with the reason beside it in text (not only in a tooltip). Put a "Stale: geometry changed after this run" tag on the results header whenever a control moves.
  - M version: the state machine in section 5.
- Effort: S for the labels, L for the real loop.
- Caveat guard: the "no re-simulation" text moves into the stale tag and the caveat strip. It is not removed.

**F2 · P0 · confirmed: no baseline-against-experiment comparison exists on screen**
- Evidence: Seen in S1, L1: "No baseline captured" on all 5 cards; "Baseline · Not captured" in the rail.
- Element: the Network performance cards.
- Problem: brief items 6 and 7 are a comparison task. The only route to one is "Use this run as baseline". After that, the user would still hold the old numbers in memory, because the cards show one value each. Few: "Is this good or bad? How good or bad? Are we on track?" (`books/text/few/few_information-dashboard-design_1e-2006_full.txt`, line 1122).
- User effort saved: no remembering 5 numbers across runs, and no subtraction (5 mental subtractions per comparison).
- Fix (rule): **comparison is a table, with columns side by side and the change computed.** Rows are the metrics. Columns are Baseline, Experiment, Change (absolute and %), and n. Above the table, one generated sentence gives the largest change. See section 6.
- Effort: M.

**F3 · P1 · confirmed: the 3D view decorates; it does not answer**
- Evidence: Seen in S1 and L1. The view is a single grey slab with two end pads and one vehicle. It has no lane markings and no signals ("No signal data"). The camera is about 3× too far out (Inferred: the slab fills about 40% of the canvas diagonal). The cross-section edits do not appear in it (Measured, F1).
- Element: the Network view, the largest region on the top screen (818×431 px canvas, Measured).
- Problem: the most valuable top-left space shows nothing the task needs. Few's rule is about 3-D graphs: "you should almost always avoid 3-D graphs" (`books/text/few/few_information-dashboard-design_1e-2006_full.txt`, line 1422). A street scene is spatial, not a graph, so 3D can earn its place, but only by showing queues, signals and the section. Today it shows none of them.
- User effort saved: no orbiting and zooming to find the vehicles (each check is a drag plus a scroll); one glance to see where the queue is.
- Fix: section 4.
- Effort: M (camera and overlays) to L (intersection geometry).

**F4 · P1 · confirmed: the title promises an intersection, but the scene shows one link**
- Evidence: Seen in S1, L1. The title reads "Massachusetts Ave × Broadway" and the subtitle "Signalized intersection study". The scene is one straight edge with "No signal data".
- Problem: the first thing a planner checks is "is this my intersection?". It isn't, so they stop trusting the rest.
- User effort saved: no reconciling the title with the picture.
- Fix (rule): **the scene name and subtitle are generated from the loaded network**, for example "1 edge · 0 junctions · 0 signals". If the sample is synthetic, the header says "Synthetic sample: not the real Mass Ave × Broadway geometry". The subtitle already says "synthetic sample", but the scene still claims an intersection. S effort.
- Note: whether the sample may carry a real street name is a product and scope call. I flag it; I don't rule on it.

**F5 · P1 · confirmed: two editing models and two names for one concept**
- Evidence: Seen. S1 edits with "Lanes per direction / lane width / sidewalk width / bus toggle / bike toggle" and gives 23.8 m. S3 edits with 13 ordered strips and gives 29.60 m. The rail says "Cross-section", the tab says "Geometry", and the panel eyebrow says "Road cross-section" (3 labels, 1 concept).
- Problem: the sliders cannot express what planners change: which side the bus lane is on, buffer widths, parking, a median. The toggles hide the lane's position. Three names for one thing cost a re-read every time.
- User effort saved: one model to learn; the section is edited where it is seen.
- Fix: adopt the S3 strip editor as the product's Cross-section editor. Use one name: "Cross-section". Show a small plan-view strip diagram above the rows (coloured bands with direct labels and widths), so the row list and the picture agree. M effort.

### Data and metrics

**F6 · P1 · confirmed: the chart's axes mislead**
- Evidence: Seen in S1. The y-axis runs 0.2 / 1.2 / 2.2, so it does not start at zero. The x-axis runs 00:00 to 01:00 in "1-minute bins". The playback timeline beside it runs 00:00 to 00:05, and 58 steps of 100 ms make 5.8 s (Read). The data is one triangle built from n=3. The chart is an area chart.
- Problem: the chart shows about one minute of shape for about six seconds of data. That is three points drawn as a trend. The baseline is not at zero, so the peak looks bigger than it is.
- User effort saved: no false trend read; the chart and the scrubber share one time scale.
- Fix (rule): **lines for time series, the y-axis from zero, the x-axis equal to the simulated time actually recorded, and points (not an area) when n < 10 bins.** Add a playhead line that moves with the scrubber. Put the baseline in grey and the experiment in the accent colour. Below a minimum span, say "Too short to chart (6 s recorded)" and give the value. S effort.

**F7 · P1 · confirmed: the same missing value has two forms, and "0" is shown with n=0**
- Evidence: Seen. In S1, Throughput reads **0** veh/h with n=0, while Travel time and Bus delay read **n/a** with n=0. L1 shows Throughput as n/a.
- Problem: 0 veh/h is a claim (nothing got through). "Not measured" is a different fact. A planner reads 0 as gridlock.
- Fix (rule): **n = 0 always renders "Not measured" with its reason** ("no vehicle has left the network yet", "no bus trips in demand"). A real zero is printed only when n > 0. S effort.
- User effort saved: one fewer wrong conclusion, and no decoding of "n/a".

**F8 · P1 · confirmed: five identical cards with no order of importance**
- Evidence: Seen in S1. The five cards share one size and one weight. "No baseline captured" is repeated 5 times. Units and n are 8 px (Measured).
- Problem: Krug: "The more important something is, the more prominent it is." (`books/text/krug/krug_dont-make-me-think-revisited_3e-2014_full.txt`, line 760). For the anchor task, bus delay matters most, and it is last.
- Fix: the comparison table from F2, with rows ordered by the active question. When a bus lane is in the diff, bus delay goes first. Mark the row that changed most with one icon plus the accent colour. Say "No baseline yet" once, in the table header, not on each row. S/M effort.

### Standards

**F9 · P1 · confirmed: zero counts claim knowledge the system lacks**
- Evidence: Seen and Read (L1 Standards tab). "No evaluation results are loaded. Every rule is not evaluated." sits beside four tiles: **0** Evaluated, **0** Warnings, **0** Exceptions, **0** Not evaluated.
- Problem: if every rule is not evaluated, "Not evaluated: 0" is false. Zeros read as "nothing wrong". That is exactly the false-compliance impression the brief forbids.
- Fix (rule): **unknown counts render "—" with the reason, never 0.** For example: "Rules: not loaded (standards evaluator not connected)". See section 7. S effort.
- User effort saved: no misread "all clear".
- Caveat guard: "Not a compliance determination" stays in the strip. This fix moves it to the top of the panel.

**F10 · P1 · confirmed: a developer error is shown to planners**
- Evidence: Read (L1). "standards_unavailable: no standards evaluator configured; pass --standards-bin (or set STANDARDS_EVAL_BIN) to the standards-eval binary".
- Fix: user text: "Standards can't be checked right now: the evaluator isn't connected." Put the CLI hint behind a "Technical details" disclosure for operators. S effort.

### Trust, words and consistency

**F11 · P2 · confirmed: developer vocabulary on the user surface**
- Evidence: Read (L1, S1). "Snapshot contract v1" appears 3 times (header, rail and footer), plus "bridge", "sidecar", "P11 bridge contract", "SUMOLAB / P09", `net.xml`, `ws://127.0.0.1:8080/ws` and "scenario 0d70f5f298be". "1 steps" is ungrammatical (L1).
- Problem: each unknown term is a goodwill drain. Krug: "very few people take the time to read instructions" (`books/text/krug/krug_dont-make-me-think-revisited_3e-2014_full.txt`, line 616). Nobody will decode these labels either.
- Fix: keep a do-not-say list (bridge, sidecar, contract, P-numbers, ws URLs). Use the plain names "Simulation", "Run", "Run ID". Put the hash, seed and contract behind a "Run details" disclosure. Pluralise correctly. S effort.

**F12 · P2 · confirmed: the same disclaimer appears 3 to 4 times in 9 px type**
- Evidence: Read and Measured. "No re-simulation… no compliance determination" appears under the chart, in the footer and in the Standards panel, plus "No design-standard determination is made" in Geometry. All are 9 px at 2.4 to 2.6:1 contrast.
- Fix (rule): **state the caveat once, readably, beside the results** (one strip: "Playback of recorded runs. Not a compliance determination."). Add a chip that opens it where it applies. Never delete it. S effort.
- Caveat guard: the full text lives in the strip and in print.

**F13 · P2 · confirmed: badges look like buttons and buttons look like cards**
- Evidence: Measured. "Experiment · editable" in the header is styled as a button but is not focusable. It also repeats the rail's "Experiment · Editable". The metric cards are buttons (`aria-pressed`) whose only cue is a green border.
- Fix: make the badge plain text in the results header ("Showing: Experiment"). Give the cards a visible "Chart ▸" affordance or a selected tab underline, or make the comparison table rows the chart selector. S effort.

**F14 · P2 · probable: the top-left is spent on navigation**
- Evidence: Seen in S1. A 224 px rail holds a scenario picker and three "Design tools" that duplicate the right-hand tabs. Selecting Standards in the tabs also highlights it in the rail (Seen, L1 Standards).
- Problem: Few names "the most important real estate on the screen (at the top left)" as where key data belongs (`books/text/few/few_information-dashboard-design_1e-2006_full.txt`, line 4045).
- Fix: remove the duplicate tool list and keep one control per job (the tabs). Move Baseline and Experiment into the results header as a segmented control with a status. Collapse the rail into the header. This frees about 224 px for the scene and the table. M effort.

### Accessibility

**F15 · P1 · confirmed: text size and contrast are below the floor**
- Evidence: Measured on L1 at 1440. Of 102 visible text nodes, 81 (79%) are under 12 px: 24 at 8 px, 16 at 9 px, 25 at 10 px and 16 at 11 px. 54 text nodes are below 4.5:1. The worst are the slider min/max labels (8 px, 2.4:1) and the provenance and caveat lines (9 px, 2.43 to 2.56:1).
- Problem: this fails WCAG 1.4.3 (Contrast, minimum), and it lands on exactly the text that carries trust: the n, the units and the caveats.
- Fix (rule): **12 px minimum for anything meant to be read** (heuristic; persona type scale 12/14/16/28). Use one muted token at ≥4.5:1 on the panel background. S effort.

**F16 · P1 · confirmed: sliders have no accessible name, and nothing announces state changes**
- Evidence: Measured. The three geometry `input[type=range]` have no `aria-label`, no `<label>` and no `aria-labelledby`. The track is 4 px tall; I could not tell the thumb's hit size. No `aria-live` or `role="status"` region exists, so connection changes, step counts and errors are silent.
- Fix: label each slider ("Lanes per direction") and set `aria-valuetext` with units ("3.4 metres"). Add one polite live region for run state ("Run finished: 58 steps"). WCAG 4.1.2 Name, Role, Value and 4.1.3 Status Messages. S effort.
- Not assessable: reduced-motion handling of the 3D camera, screen-reader reading of the chart, and the thumb target size.

### Mobile (390 px) and print

**F17 · P2 · confirmed: the phone view is the desktop squeezed**
- Evidence: Seen (L1 390). The page is 2,160 px tall (Measured). An icon-only nav row has 5 unlabelled icons. Sliders are 129 px wide in a ~330 px panel (Measured). "Total road width23.8 m" renders with no space (Seen). The Bus delay card is orphaned on its own row. In L2 at 390, the 3D canvas starts about 1,100 px down, and the axis legend overlaps "right-drag to pan" (Seen).
- Fix (rule): **the phone shows the answer, not the workbench.** Order: header, result sentence, the comparison table (metric | change), the caveat strip, then the scene. Geometry editing goes behind "Edit cross-section (13 elements)". Icons get text labels.

**F18 · P2 · confirmed: print loses the 3D view and the control state**
- Evidence: Seen (print emulation, 2 pages). The 3D canvas prints blank, toggles print as empty outlines (on or off is lost), and the controls print. There is no date or run ID block.
- Fix: a print stylesheet. Add a cover strip (scenario, run ID, date, design revision, caveat). Print a static snapshot image of the 3D view. Print the cross-section as a table and the comparison table in full. Hide the playback controls.

---

## 4. 3D critique: what the scene should do

The scene earns its space only if it answers **"where do vehicles queue, and does my edit move that?"** Today it answers neither (F3).

- **Default camera:** a top-down oblique framed on the junction box and about 150 m of each approach (heuristic). North stays up and the compass stays. Opening at "Top" with the stop lines in frame beats an orbit nobody needs. Perspective is a choice, not the default.
- **Scene content, from the cross-section:** lanes, markings, the bus lane coloured and labelled "Bus", bike lanes, and signal heads at the stop lines. Reuse the S3 renderer for the road surface so the product and the prototype share one language.
- **Overlays (one accent, the rest grey):**
  - Vehicles: stopped vehicles in the accent colour, moving ones grey, buses with a distinct shape plus a "B" label (never colour alone).
  - Queue extent per approach: a bracket with a direct label ("NB 14 veh · 96 m").
  - Signal state: the head colour plus a text label (G/Y/R) per approach.
  - Baseline ghost: when a baseline exists, its maximum queue extent is drawn as a dashed grey outline beside the experiment's solid bracket. The user compares on the street itself, not from memory.
- **Run controls:** play and scrub the sim clock in real simulated time (one scale shared with the chart, F6). Add a signal-phase band under the scrubber, one row per phase, and markers at queue peaks. Clicking a marker jumps there.
- **Edit preview:** while the cross-section is edited, the road redraws immediately. Vehicles are hidden, and a banner reads "Preview: not simulated. Run to see traffic." This keeps the instant feedback without mixing new geometry with old traffic.
- **States:** a loading skeleton with "Loading network (n edges)"; empty, as in S2 (keep it); an error naming what failed and offering a retry; and stale, a grey wash plus a "Stale: geometry changed" tag.
- Hypothesis to test: planners may prefer a 2D plan as the default, with 3D on demand. Test both (section 9).

## 5. Run/edit loop: control flow and visible states

```
          edit any control
 [Current] ───────────────► [Edited · results stale]
     ▲                              │ Run experiment
     │                              ▼
     │                     [Building network]  (cross-section → net, Cancel)
     │                              │
     │                              ▼
     │                     [Running  34% · 2:10 of 6:00 sim]  (live stream, Cancel)
     │                       │                    │
     │                    finished              failed
     │                       ▼                    ▼
     └──────────── [Results current · rev 7]  [Failed at <step>: <reason> · Retry]
                                                 (last good results stay, tagged "rev 6, stale")
```

Rules:
1. **One primary button** whose label is the state: "Run experiment" (Edited), "Cancel run" (Building or Running), "Results current" (disabled, Current).
2. **Every result carries its design revision** ("rev 7") and the revision of the baseline it is compared with. Results from an older revision are tagged stale and greyed, never silently shown.
3. **Playback is separate from running.** Scrubbing replays a finished run and never re-simulates. Keep the existing caveat, once (F12).
4. **"Freeze as baseline"** is enabled only in the Current state. It confirms "Baseline frozen: rev 7, seed 42, 6:00 sim". After that the baseline is read-only, and "Reset experiment" returns the experiment to the baseline's design.
5. **Same seed and same demand by default** for the baseline and the experiment. The comparison header says so ("same seed 42, same demand"). A difference in either is shown as a warning tag, because the comparison is no longer like for like.
6. Until runs exist in the build: show the Edited state and a disabled Run button with the reason "Runs are not available in this build", as visible text (F1, S version).

## 6. Metrics and comparison: answer first

Replace the five cards with this block (values are S1's where shown; "—" means not measured):

```
Results · rev 7 vs baseline rev 6 · same seed 42 · 6:00 simulated         [Stale?]
Bus delay fell 18 s per bus (−24%); car delay rose 6 s (+5%).   ← generated sentence

Metric (unit)            Baseline   Experiment   Change           n (B / E)
▸ Bus delay (s/bus)         —           —        —  not measured   0 / 0
  Average delay (s/veh)     —          1.2       —  no baseline    – / 3
  Max queue (veh)           —          0.0       —                 – / 58
  Throughput (veh/h)        —           —        —  not measured   0 / 0
  Travel time (s/veh)       —           —        —  not measured   0 / 0
  [By approach (4) ▾]  [Over time ▾]
```

- The headline sentence is **generated** from the largest absolute change, signed, with the unit and the %. It is never typed copy. It says "No baseline yet: freeze one to compare" when there is none. (The example numbers in the sentence are illustrative of the form only; there is no real comparison run.)
- Row order follows the edit. A bus-lane change puts bus delay first. The row with the largest relative change gets one icon plus the accent colour.
- Change cells show direction in words and sign ("−18 s, better"), not colour alone. "Better" depends on the metric (lower delay is better, higher throughput is better), so the system computes it.
- Precision: one decimal in the table, exact values in "Run details".
- Behind disclosure: per-approach rows, the time series (small multiples, baseline grey and experiment accent, y from 0, F6), and the n and sample definitions.
- Signal state gets its own row group once signals exist: cycle length, green split per approach, and the phase band (section 4).

## 7. Standards: honest states

One strip at the top of the Standards panel, generated:

```
Massachusetts standards · 12 rules · not a compliance determination
 ✓ 6 meet   ✕ 1 does not meet   ⚠ 2 warnings   ⚑ 1 exception   ◌ 2 not evaluated
```

- **Five states, each with its own icon plus text:** meets, does not meet, warning, exception, not evaluated. "Not evaluated" uses a dashed circle in grey. It is the quietest state, but always counted, and it never reads as OK.
- **Unknown counts render "—", not 0** (F9). When the evaluator is down, the strip reads "Rules not loaded: evaluator not connected".
- Each rule row has the rule name, a source chip (document, edition, section) that opens the clause verbatim in a side panel, the design value against the requirement as one bullet row, the state, and for "not evaluated" the reason ("no data: sidewalk clear width not modelled").
- Rows are sorted worst first. When a rule's state changed against the baseline, a "changed" tag appears and the strip's count says "2 changed".
- Never use "compliant", "pass" or a total score. "Meets" is defined in the panel's help text, one layer down, as "meets this rule's evaluated predicate only".
- Which state a borderline rule belongs in, and how an exception is worded, is for the standards owner (the Dana role) to rule. I flag it; I don't rule.

## 8. Mobile, print, accessibility, empty/loading/error states

- **390 px:** see F17 and the sketch in section 9.
- **Print:** see F18. The cover strip is: scenario · run IDs · date · design revisions · caveat. The comparison table and standards table print in full, with no disclosures collapsed.
- **Accessibility:** F15 and F16, plus: a text alternative for the scene that lists the queues per approach (the same data as the brackets); the chart's data reachable as a table; reduced motion pauses autoplay and camera tweening (not assessed).
- **State matrix** (each region must design all of these):

| Region | Empty | Loading | Running | Stale | Error | Partial |
|---|---|---|---|---|---|---|
| Scene | S2 card (keep) | skeleton + "Loading network" | live vehicles | grey wash + tag | reason + Retry | "No signal data" as a tag |
| Results | "No run yet: Run experiment" | row skeletons | streaming values, tagged "live" | rows greyed + "rev 6" | last good + reason | "not measured" per row, with reason |
| Standards | "Rules not loaded" | — | — | "changed since run" | plain message + Technical details | counts with "—" |

## 9. Proposed screen structure (next implementation pass)

Desktop, first two screens:

```
+------------------------------------------------------------------------------------------+
| SUMO Lab · Mass Ave × Broadway (synthetic sample) · Cambridge MA      ● Simulation ready  |
+------------------------------------------------------------------------------------------+
| [Baseline rev 6 · frozen] [Experiment rev 7 · edited ●]     [ Run experiment ]  Run details|
| ⚠ Results are from rev 6; geometry changed. Playback only · not a compliance determination|
+------------------------------------------------------------+-----------------------------+
| RESULT  Bus delay fell 18 s/bus (−24%); car delay +6 s     | Cross-section · 13 elements |
| Metric       Baseline  Experiment  Change    n             | [plan strip: SW|BK|BUS|TL..]|
| ▸Bus delay      42        24       −18 better 22/24        | 1  2.4 Sidewalk     ↑ ↓ ×   |
|  Avg delay     118       124        +6 worse  310/305      | 2  1.8 Bike lane    ↑ ↓ ×   |
|  Max queue      14        17        +3 worse   NB          | 3  3.3 Bus lane     ↑ ↓ ×   |
|  Throughput    980       965       −15        —            | …                            |
|  [By approach (4)] [Over time]                             | Total 29.6 m  [+ Add]        |
+------------------------------------------------------------+ Tabs: Cross-section|Demand| |
| SCENE  (Top view default)  queue brackets, baseline ghost  |       Standards (◌2 ⚠2)     |
| [ ▶ ]──────●──────────── 2:10 / 6:00 sim   phase band ▓▒░  |                             |
+------------------------------------------------------------+-----------------------------+
| Standards · 12 rules: ✓6 ✕1 ⚠2 ⚑1 ◌2 · not a compliance determination   [Open]         |
+------------------------------------------------------------------------------------------+
```

(The numbers in the wireframe show the shape only. They are not real results. Real numbers come from the run.)

390 px: header strip → state + Run button → result sentence → comparison table (metric | change, tap a row for B/E/n) → caveat strip → standards counts → scene (Top view) → "Edit cross-section (13)" → "Open on desktop for the full editor".

**Test plan (because I am not user research):** 5 to 8 planners or traffic engineers, 15 minutes each, on the existing build first and then the redesign. Task: "Add a bus lane and tell me whether buses got faster and what it cost cars." Measure time to the answer, first-click success (Run), whether they mistake old results for new ones (F1), and a "say what the page told you" retell. About 20 people only if you need benchmark timings (heuristic, NN/g).

## 10. Top five changes, in order

1. **Results header with design revision, a stale tag and a Run button** whose label is the state. Until runs are wired: a disabled Run button with the reason as text (F1). *S, ships in a day.*
2. **Replace the five cards with the baseline | experiment | change table and the generated sentence**; "not measured" with its reason for n = 0 (F2, F7, F8). *M.*
3. **Raise the type and contrast floor, and name the controls**: 12 px minimum, 4.5:1, slider labels, one live region (F15, F16). *S, ships in a day.*
4. **Honest standards states**: "—" not 0, a plain-language error, five icon-plus-text states, one caveat strip (F9, F10, F12). *S, ships in a day.*
5. **Make the scene answer the question**: Top view on the junction, the cross-section drawn from the strip editor, stopped vehicles in the accent colour, queue brackets, a baseline ghost, and a "Preview: not simulated" banner while editing (F3, F5). *M to L.*

Then: F6 chart axes · F4 generated scene name · F14 remove the duplicate rail · F17 the phone order · F18 print.

---

## 11. Not assessable, not assessed, out of scope

- Not assessable from static screens or my visit: a 58-step live run (I only saw 1 step live), playback behaviour while running, bus-lane toggle effects (I moved only the lanes slider), the thumb target size, screen-reader output, reduced motion, and a second scenario or jurisdiction (only one exists).
- Not assessed: dark mode; performance with many vehicles; the WebSocket reconnect flow (my first load logged "WebSocket is closed before the connection is established" and then connected).
- Out of scope, noted once: the bridge contract design; whether a synthetic sample may use a real street name (a product call); standards rule meaning (the standards owner's call).

## SOURCES OPENED
- `books/text/few/few_information-dashboard-design_1e-2006_full.txt` line 1122, "Is this good or bad? How good or bad? Are we on track?" Used for F2 (context for numbers).
- `books/text/few/few_information-dashboard-design_1e-2006_full.txt` line 1422, "you should almost always avoid 3-D graphs". Used for F3, with my note that a street scene is not a graph.
- `books/text/few/few_information-dashboard-design_1e-2006_full.txt` line 4045, "the most important real estate on the screen (at the top left)". Used for F14.
- `books/text/krug/krug_dont-make-me-think-revisited_3e-2014_full.txt` line 760, "The more important something is, the more prominent it is." Used for F8.
- `books/text/krug/krug_dont-make-me-think-revisited_3e-2014_full.txt` line 616, "very few people take the time to read instructions". Used for F11.
- `books/INDEX.md`. Used to choose the files above.
- Also opened (product): `docs/product/MARA_BRIEF.md`, the three supplied PNGs, and my own captures of L1 and L2.

## NOT LOOKED UP
- WCAG 2.2 criteria numbers (1.4.3, 4.1.2, 4.1.3): from general knowledge, not checked against the W3C text in this session.
- "5 to 8 users, about 20 for benchmarks": persona notes citing NN/g, not re-checked.
- 12 px minimum, a camera framing of about 150 m, and "3× too far out": heuristics, as labelled.
- The strip editor matching how planners draw sections: my experience, not a source.
