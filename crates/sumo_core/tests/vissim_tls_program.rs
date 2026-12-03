//! End-to-end check that a `<tlLogic>` with programID `vissimW74Vap` / `vissimW74Rbc` is driven by the
//! VISSIM signal engine inside a running simulation (`ms_vissim_w74_traffic_light_logic.rs`).
//!
//! The network is a hand-written cross: one traffic-light junction `C` with two conflicting links,
//! link 0 = `WC -> CE` (west approach), link 1 = `SC -> CN` (south approach); vehicles flow on both.
//! An induction loop `det_S` sits on the south approach. The VISSIM programs come from an additional
//! file loaded after the loop, because a `<tlLogic>` in the net file is initialised before any
//! additional detector exists. Each run steps the simulation through libsumo and records, per step,
//! the TLS state, the state of the two `MSLink`s themselves and the loop count.
//!
//! Every scenario runs in its own child process (see `run`).

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use sumo_core::libsumo::induction_loop::InductionLoop;
use sumo_core::libsumo::simulation::Simulation;
use sumo_core::libsumo::traffic_light::TrafficLight;
use sumo_core::microsim::ms_lane::MSLane;
use sumo_core::microsim::ms_net::MSNet;
use utils::common::msg_handler::{register_device, with_instance, MsgType};


const NET: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<net version="1.20" junctionCornerDetail="5" limitTurnSpeed="5.50">
    <location netOffset="0.00,0.00" convBoundary="0.00,0.00,200.00,200.00" origBoundary="0.00,0.00,200.00,200.00" projParameter="!"/>
    <edge id="WC" from="W" to="C" priority="1">
        <lane id="WC_0" index="0" speed="13.89" length="96.80" shape="0.00,98.40 96.80,98.40"/>
    </edge>
    <edge id="CE" from="C" to="E" priority="1">
        <lane id="CE_0" index="0" speed="13.89" length="96.80" shape="103.20,98.40 200.00,98.40"/>
    </edge>
    <edge id="SC" from="S" to="C" priority="1">
        <lane id="SC_0" index="0" speed="13.89" length="96.80" shape="101.60,0.00 101.60,96.80"/>
    </edge>
    <edge id="CN" from="C" to="N" priority="1">
        <lane id="CN_0" index="0" speed="13.89" length="96.80" shape="101.60,103.20 101.60,200.00"/>
    </edge>
    <tlLogic id="C" type="static" programID="0" offset="0">
        <phase duration="20" state="Gr"/>
        <phase duration="3"  state="yr"/>
        <phase duration="20" state="rG"/>
        <phase duration="3"  state="ry"/>
    </tlLogic>
    <junction id="C" type="traffic_light" x="100.00" y="100.00" incLanes="WC_0 SC_0" intLanes="" shape="96.80,103.20 103.20,103.20 103.20,96.80 96.80,96.80">
        <request index="0" response="00" foes="10" cont="0"/>
        <request index="1" response="00" foes="01" cont="0"/>
    </junction>
    <junction id="W" type="dead_end" x="0.00" y="100.00" incLanes="" intLanes="" shape="0.00,100.00 0.00,96.80"/>
    <junction id="E" type="dead_end" x="200.00" y="100.00" incLanes="CE_0" intLanes="" shape="200.00,96.80 200.00,100.00"/>
    <junction id="S" type="dead_end" x="100.00" y="0.00" incLanes="" intLanes="" shape="100.00,0.00 103.20,0.00"/>
    <junction id="N" type="dead_end" x="100.00" y="200.00" incLanes="CN_0" intLanes="" shape="103.20,200.00 100.00,200.00"/>
    <connection from="WC" to="CE" fromLane="0" toLane="0" tl="C" linkIndex="0" dir="s" state="O"/>
    <connection from="SC" to="CN" fromLane="0" toLane="0" tl="C" linkIndex="1" dir="s" state="O"/>
</net>
"#;

const ROUTES: &str = r#"<routes>
    <vType id="car" accel="2.6" decel="4.5" sigma="0" length="5" minGap="2.5"/>
    <route id="we" edges="WC CE"/>
    <route id="sn" edges="SC CN"/>
    <flow id="w" type="car" route="we" begin="0" end="40" period="5" departSpeed="max"/>
    <flow id="s" type="car" route="sn" begin="0" end="40" period="5" departSpeed="max"/>
</routes>
"#;

/// The loop every scenario has; port 2 of the signal engine where configured.
const LOOP: &str = r#"<inductionLoop id="det_S" lane="SC_0" pos="80" period="3600" file="det.xml"/>"#;

/// VAP program: leave stage 1 (K1, west) for stage 2 (K2, south) after at least 2 s of stage 1 and
/// once the south loop (port 2) has counted a vehicle front end.
const VAP: &str = "PROGRAM p; IF Stage_active(1) AND (Stage_duration(1) >= 2) AND (Front_ends(2) > 0) THEN Interstage(1, 2) END.";
/// K1 = signal group 1 (link 0), K2 = signal group 2 (link 1); interstage 1 -> 2 is 3 s long.
const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
    $STARTING_STAGE\n$\nstage_1\n\
    $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
    $END\n";

/// Fallback phases of the VISSIM programs, deliberately unlike the net's program "0".
const FALLBACK_PHASES: &str = r#"<phase duration="10" state="Gr"/>
        <phase duration="2"  state="yr"/>
        <phase duration="10" state="rG"/>
        <phase duration="2"  state="ry"/>"#;

const FALLBACK_WARNING: &str = "running the loaded phases instead";

/// One simulation step: time (s) at which it ran, TLS state, the two link states read from the
/// `MSLink`s, active programID and vehicles that entered `det_S` during the step.
#[derive(Debug, Clone)]
struct Step {
    t: i64,
    tls: String,
    links: String,
    program: String,
    det: i32,
}

struct Run {
    steps: Vec<Step>,
    warnings: String,
    arrived: i32,
}

/// Message device that keeps what it is given.
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn link_char(lane: &str) -> char {
    let l = MSLane::dictionary_2(lane);
    assert!(!l.is_null(), "lane {lane} not loaded");
    let links = l.get_link_cont();
    assert_eq!(links.len(), 1, "lane {lane}");
    char::from(links[0].get_state() as u8)
}

const ENV_NAME: &str = "VISSIM_TLS_PROGRAM_SCENARIO";
const ENV_LOGIC: &str = "VISSIM_TLS_PROGRAM_LOGIC";
const ENV_STEPS: &str = "VISSIM_TLS_PROGRAM_STEPS";

/// Runs one scenario in a child process (this test binary, filtered to `scenario_child`): edges and
/// junctions live in process-wide dictionaries, so a second network cannot be loaded in one process.
fn run(name: &str, tl_logic: &str, steps: i64) -> Run {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "scenario_child", "--nocapture", "--test-threads", "1"])
        .env(ENV_NAME, name)
        .env(ENV_LOGIC, tl_logic)
        .env(ENV_STEPS, steps.to_string())
        .output()
        .expect("spawn test binary");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "scenario {name} failed:\n{stdout}\n{}", String::from_utf8_lossy(&out.stderr));
    let mut r = Run { steps: Vec::new(), warnings: String::new(), arrived: -1 };
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("@@STEP ") {
            let f: Vec<&str> = rest.split(' ').collect();
            r.steps.push(Step { t: f[0].parse().unwrap(), tls: f[1].into(), links: f[2].into(), program: f[3].into(), det: f[4].parse().unwrap() });
        } else if let Some(rest) = line.strip_prefix("@@WARN ") {
            r.warnings.push_str(rest);
            r.warnings.push('\n');
        } else if let Some(rest) = line.strip_prefix("@@ARRIVED ") {
            r.arrived = rest.parse().unwrap();
        }
    }
    assert_eq!(r.steps.len() as i64, steps, "scenario {name}:\n{stdout}");
    r
}

/// The child side of `run`: does nothing unless started by it.
#[test]
fn scenario_child() {
    let Ok(name) = std::env::var(ENV_NAME) else { return };
    let r = run_in_process(&name, &std::env::var(ENV_LOGIC).unwrap(), std::env::var(ENV_STEPS).unwrap().parse().unwrap());
    // leading newline: with --nocapture libtest prints "test scenario_child ... " without one
    let mut out = String::from("\n");
    for s in &r.steps {
        out.push_str(&format!("@@STEP {} {} {} {} {}\n", s.t, s.tls, s.links, s.program, s.det));
    }
    for w in r.warnings.lines() {
        out.push_str(&format!("@@WARN {w}\n"));
    }
    out.push_str(&format!("@@ARRIVED {}\n", r.arrived));
    let mut so = std::io::stdout().lock();
    so.write_all(out.as_bytes()).unwrap();
    so.flush().unwrap();
}

/// Loads the cross with `tl_logic` (empty: none) after the loop in the additional file and runs `steps` steps.
fn run_in_process(name: &str, tl_logic: &str, steps: i64) -> Run {
    let dir: PathBuf = std::env::temp_dir().join(format!("sumo_core_vissim_tls_program_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("net.net.xml"), NET).unwrap();
    std::fs::write(dir.join("routes.rou.xml"), ROUTES).unwrap();
    std::fs::write(dir.join("p.vap"), VAP).unwrap();
    std::fs::write(dir.join("p.pua"), PUA).unwrap();
    std::fs::write(dir.join("add.add.xml"), format!("<additional>\n    {LOOP}\n    {tl_logic}\n</additional>\n")).unwrap();
    // warnings and errors go to this device as well as to stderr
    let log = dir.join("errors.log").to_string_lossy().into_owned();
    let captured = Arc::new(Mutex::new(Vec::new()));
    register_device(&log, Box::new(Capture(captured.clone())));
    let p = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let args: Vec<String> = [
        "-n", &p("net.net.xml"), "-r", &p("routes.rou.xml"), "-a", &p("add.add.xml"),
        "--no-step-log", "true", "--error-log", &log, "--seed", "42",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    Simulation::load(&args);
    assert!(Simulation::is_loaded(), "{name}: network not loaded");
    let mut out = Vec::new();
    for _ in 0..steps {
        let t = MSNet::get_instance().get_current_time_step() / 1000;
        Simulation::step(0.0);
        out.push(Step {
            t,
            tls: TrafficLight::get_red_yellow_green_state("C"),
            links: [link_char("WC_0"), link_char("SC_0")].iter().collect(),
            program: TrafficLight::get_program("C"),
            det: InductionLoop::get_last_step_vehicle_number("det_S"),
        });
    }
    let arrived = MSNet::get_instance().m().get_vehicle_control().get_arrived_vehicle_no();
    // the warning handler is dropped on close: read the device before that
    with_instance(MsgType::Warning, |h| h.clear(true));
    let warnings = String::from_utf8_lossy(&captured.lock().unwrap()).into_owned();
    Simulation::close("test done");
    Run { steps: out, warnings, arrived }
}

/// (time, state) at every change of the link states.
fn switches(steps: &[Step]) -> Vec<(i64, String)> {
    let mut out: Vec<(i64, String)> = Vec::new();
    for s in steps {
        if out.last().map(|l| l.1.as_str()) != Some(s.links.as_str()) {
            out.push((s.t, s.links.clone()));
        }
    }
    out
}

fn sw(v: &[(i64, &str)]) -> Vec<(i64, String)> {
    v.iter().map(|(t, s)| (*t, s.to_string())).collect()
}

fn at(steps: &[Step], t: i64) -> &str {
    &steps.iter().find(|s| s.t == t).unwrap().links
}

fn first_detection(steps: &[Step]) -> i64 {
    steps.iter().find(|s| s.det > 0).expect("a vehicle reaches det_S").t
}

fn vissim_logic(program: &str, params: &str) -> String {
    format!(
        r#"<tlLogic id="C" type="static" programID="{program}" offset="0">
        {FALLBACK_PHASES}
        <param key="vissim.linkGroups" value="1 2"/>
        {params}
    </tlLogic>"#
    )
}

fn vap_logic() -> String {
    vissim_logic(
        "vissimW74Vap",
        r#"<param key="vissim.vap" value="p.vap"/>
        <param key="vissim.pua" value="p.pua"/>
        <param key="vissim.detector.det_S" value="2"/>
        <param key="vissim.timing.1" value="2 0 0 0"/>
        <param key="vissim.timing.2" value="0 1 0 0"/>"#,
    )
}

fn rbc_logic() -> String {
    // group 1 on recall, group 2 only when det_S (port 2) calls it; tenths of a second
    vissim_logic(
        "vissimW74Rbc",
        r#"<param key="vissim.detector.det_S" value="2"/>
        <param key="vissim.detectorGroup.2" value="2"/>
        <param key="vissim.phase.1" value="0 0 50 20 200 30 20 1"/>
        <param key="vissim.phase.2" value="0 0 50 20 200 30 20 0"/>"#,
    )
}

/// What the net's own fixed-time program "0" does on the same network and traffic.
fn static_run() -> Run {
    run("static", "", 60)
}

#[test]
fn static_program_runs_fixed_time() {
    let r = static_run();
    assert!(!r.warnings.contains(FALLBACK_WARNING), "{}", r.warnings);
    assert!(r.steps.iter().all(|s| s.program == "0" && s.tls == s.links));
    assert_eq!(switches(&r.steps), sw(&[(0, "Gr"), (20, "yr"), (23, "rG"), (43, "ry"), (46, "Gr")]));
    assert!(r.arrived > 0);
}

#[test]
fn vap_program_drives_link_states() {
    let r = run("vap", &vap_logic(), 60);
    assert!(!r.warnings.contains(FALLBACK_WARNING), "{}", r.warnings);
    assert!(r.steps.iter().all(|s| s.program == "vissimW74Vap"));
    // the MSLinks carry exactly what the engine reports as the TLS state
    assert!(r.steps.iter().all(|s| s.tls == s.links), "{:?}", r.steps);
    // stage 1 holds until det_S counts the first south vehicle, then the PUA interstage 1 -> 2 runs:
    // K1 amber 2 s, K2 red-amber 1 s ('u'), then stage 2 stays (the program has no way back)
    let d = first_detection(&r.steps);
    assert!(d > 2, "detection at {d} must come after the 2 s minimum of stage 1");
    assert!(r.steps.iter().filter(|s| s.t < d).all(|s| s.links == "Gr"));
    assert_eq!(switches(&r.steps), sw(&[(0, "Gr"), (d + 1, "yr"), (d + 3, "rr"), (d + 4, "ru"), (d + 5, "rG")]));
    assert_eq!((at(&r.steps, d), at(&r.steps, d + 1), at(&r.steps, d + 4), at(&r.steps, 59)), ("Gr", "yr", "ru", "rG"));
    assert!(r.arrived > 0);

    // the same network with the fixed-time program gives a different sequence
    let s = static_run();
    assert_ne!(switches(&s.steps), switches(&r.steps));
    assert!(!s.steps.iter().any(|x| x.links == "ru" || x.links == "rr"));
    let differing = r.steps.iter().zip(&s.steps).filter(|(a, b)| a.links != b.links).count();
    assert!(differing > 30, "only {differing} of 60 steps differ");
}

#[test]
fn vap_without_program_falls_back_once() {
    // programID selects the engine but there is no 'vissim.vap'/'vissim.pua'
    let r = run("vap_fallback", &vissim_logic("vissimW74Vap", ""), 60);
    assert_eq!(r.warnings.matches(FALLBACK_WARNING).count(), 1, "{}", r.warnings);
    assert!(r.warnings.contains("Traffic light 'C' program 'vissimW74Vap': parameter 'vissim.vap' is missing"), "{}", r.warnings);
    assert!(r.steps.iter().all(|s| s.program == "vissimW74Vap" && s.tls == s.links));
    // the loaded phases run as a static program: 10 / 2 / 10 / 2
    assert_eq!(switches(&r.steps), sw(&[(0, "Gr"), (10, "yr"), (12, "rG"), (22, "ry"), (24, "Gr"), (34, "yr"), (36, "rG"), (46, "ry"), (48, "Gr"), (58, "yr")]));
    assert_eq!(r.steps.len(), 60);
    assert!(r.arrived > 0);
}

#[test]
fn rbc_program_drives_link_states() {
    let r = run("rbc", &rbc_logic(), 60);
    assert!(!r.warnings.contains(FALLBACK_WARNING), "{}", r.warnings);
    assert!(r.steps.iter().all(|s| s.program == "vissimW74Rbc" && s.tls == s.links));
    let d = first_detection(&r.steps);
    // group 1 (recall) is green from the engine's first step until det_S calls group 2
    assert!(r.steps.iter().filter(|s| s.t < d).all(|s| s.links == "Gr"));
    let got = switches(&r.steps);
    eprintln!("rbc switches (detection at {d}): {got:?}");
    assert!(got.iter().any(|(_, s)| s == "rG"), "group 2 never served: {got:?}");
    assert_ne!(got, switches(&static_run().steps));
}

#[test]
fn rbc_without_phases_falls_back_once() {
    let r = run("rbc_fallback", &vissim_logic("vissimW74Rbc", ""), 30);
    assert_eq!(r.warnings.matches(FALLBACK_WARNING).count(), 1, "{}", r.warnings);
    assert!(r.warnings.contains("Traffic light 'C' program 'vissimW74Rbc': no 'vissim.phase.<sg>' parameter"), "{}", r.warnings);
    assert_eq!(switches(&r.steps), sw(&[(0, "Gr"), (10, "yr"), (12, "rG"), (22, "ry"), (24, "Gr")]));
}
