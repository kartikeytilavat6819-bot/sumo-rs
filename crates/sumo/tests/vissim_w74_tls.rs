//! VISSIM VAP / RBC signal control selected through the TLS programID (`vissimW74Vap` / `vissimW74Rbc`).
//! The reference signal net's TLS is rewritten per test; `SaveTLSStates` records the state of every step.

use std::path::PathBuf;
use std::process::Command;

const TLS: &str = "1802245009";
const STATIC_PROGRAM: &str = r#"<tlLogic id="1802245009" type="static" programID="0" offset="0">
        <phase duration="82" state="GGGGg"/>
        <phase duration="3"  state="yyyyy"/>
        <phase duration="5"  state="rrrrr"/>
    </tlLogic>"#;
const PHASES: &str = r#"<phase duration="82" state="GGGGg"/>
        <phase duration="3"  state="yyyyy"/>
        <phase duration="5"  state="rrrrr"/>"#;

// Program and PUA of vissim_w74::sumo_signal_adapter::tests::vap_path: stage 1 (K1) -> stage 2 (K2) after 2 s.
const VAP: &str = "PROGRAM p; IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END.";
const PUA: &str = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
    $STARTING_STAGE\n$\nstage_1\n\
    $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n\
    $END\n";

/// Runs sumo for `end` seconds with `tl_logic` in place of the reference TLS program.
/// Returns (time, programID, state) per step and the warnings sumo printed.
fn run(name: &str, tl_logic: &str, end: u32) -> (Vec<(String, String, String)>, String) {
    let case = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/oracle/cases/signal");
    let dir: PathBuf = std::env::temp_dir().join(format!("sumo_vissim_w74_tls_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let net = std::fs::read_to_string(format!("{case}/ref.net.xml")).unwrap().replace("\r\n", "\n");
    assert!(net.contains(STATIC_PROGRAM), "reference TLS changed");
    std::fs::write(dir.join("net.xml"), net.replace(STATIC_PROGRAM, tl_logic)).unwrap();
    std::fs::write(dir.join("p.vap"), VAP).unwrap();
    std::fs::write(dir.join("p.pua"), PUA).unwrap();
    std::fs::write(
        dir.join("add.xml"),
        format!(r#"<additional><timedEvent type="SaveTLSStates" source="{TLS}" dest="tls.xml"/></additional>"#),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sumo"))
        .current_dir(&dir)
        .args(["-n", "net.xml", "-a", "add.xml", "--end", &end.to_string(), "--no-step-log", "true"])
        .output()
        .expect("spawn sumo");
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "sumo failed:\n{log}");
    let xml = std::fs::read_to_string(dir.join("tls.xml")).expect("tlsStates written");
    let attr = |line: &str, a: &str| {
        let start = line.find(&format!(" {a}=\"")).unwrap() + a.len() + 3;
        line[start..].split('"').next().unwrap().to_string()
    };
    let states = xml
        .lines()
        .filter(|l| l.contains("<tlsState "))
        .map(|l| (attr(l, "time"), attr(l, "programID"), attr(l, "state")))
        .collect();
    (states, log)
}

fn states(rows: &[(String, String, String)]) -> Vec<&str> {
    rows.iter().map(|r| r.2.as_str()).collect()
}

fn vissim_logic(program: &str, params: &str) -> String {
    format!(
        r#"<tlLogic id="{TLS}" type="static" programID="{program}" offset="0">
        {PHASES}
        <param key="vissim.linkGroups" value="1 1 2 2 2"/>
        {params}
    </tlLogic>"#
    )
}

const FALLBACK: &str = "running the loaded phases instead";

/// State switches of the unmodified static program: (first time, state).
fn static_switches() -> Vec<(String, &'static str)> {
    vec![("0.00".into(), "GGGGg"), ("82.00".into(), "yyyyy"), ("85.00".into(), "rrrrr"), ("90.00".into(), "GGGGg")]
}

fn switches(rows: &[(String, String, String)]) -> Vec<(String, &str)> {
    let mut out: Vec<(String, &str)> = Vec::new();
    for (t, _, s) in rows {
        if out.last().map(|l| l.1) != Some(s.as_str()) {
            out.push((t.clone(), s.as_str()));
        }
    }
    out
}

#[test]
fn vap_program_drives_links() {
    let logic = vissim_logic("vissimW74Vap", r#"<param key="vissim.vap" value="p.vap"/>
        <param key="vissim.pua" value="p.pua"/>
        <param key="vissim.timing.1" value="2 0 0 0"/>
        <param key="vissim.timing.2" value="0 1 0 0"/>"#);
    let (rows, log) = run("vap", &logic, 10);
    assert!(!log.contains(FALLBACK), "{log}");
    assert!(rows.iter().all(|r| r.1 == "vissimW74Vap"));
    // t=0 shows the loaded phase until the engine's first tick; then the sequence of sumo_signal_adapter::tests::vap_path
    assert_eq!(
        states(&rows),
        ["GGGGg", "GGrrr", "yyrrr", "yyrrr", "rrrrr", "rruuu", "rrGGG", "rrGGG", "rrGGG", "rrGGG"]
    );
}

#[test]
fn rbc_program_drives_links() {
    let logic = vissim_logic("vissimW74Rbc", r#"<param key="vissim.phase.1" value="0 0 50 20 200 30 20 1"/>
        <param key="vissim.phase.2" value="0 0 50 20 200 30 20 1"/>"#);
    let (rows, log) = run("rbc", &logic, 30);
    assert!(!log.contains(FALLBACK), "{log}");
    assert!(rows.iter().all(|r| r.1 == "vissimW74Rbc"));
    // both groups on recall: min green 5 s, yellow 3 s, red clearance 2 s (rbc_runtime timing in tenths)
    assert_eq!(
        switches(&rows),
        [
            ("0.00".to_string(), "GGGGg"),
            ("1.00".to_string(), "GGrrr"),
            ("6.00".to_string(), "yyrrr"),
            ("9.00".to_string(), "rrrrr"),
            ("11.00".to_string(), "rrGGG"),
            ("16.00".to_string(), "rryyy"),
            ("19.00".to_string(), "rrrrr"),
            ("21.00".to_string(), "GGrrr"),
            ("26.00".to_string(), "yyrrr"),
            ("29.00".to_string(), "rrrrr"),
        ]
    );
}

#[test]
fn other_program_ids_keep_static_behaviour() {
    let (rows, log) = run("static", STATIC_PROGRAM, 95);
    assert!(!log.contains(FALLBACK));
    assert!(rows.iter().all(|r| r.1 == "0"));
    assert_eq!(switches(&rows), static_switches());
}

#[test]
fn missing_detector_falls_back_to_loaded_phases_once() {
    let logic = vissim_logic("vissimW74Vap", r#"<param key="vissim.vap" value="p.vap"/>
        <param key="vissim.pua" value="p.pua"/>
        <param key="vissim.detector.nope" value="1"/>"#);
    let (rows, log) = run("missing_det", &logic, 95);
    assert_eq!(log.matches(FALLBACK).count(), 1, "{log}");
    assert!(log.contains("induction loop 'nope' is not known"), "{log}");
    assert_eq!(switches(&rows), static_switches());
}

#[test]
fn missing_program_falls_back_to_loaded_phases_once() {
    let (rows, log) = run("no_program", &vissim_logic("vissimW74Vap", ""), 95);
    assert_eq!(log.matches(FALLBACK).count(), 1, "{log}");
    assert!(log.contains("parameter 'vissim.vap' is missing"), "{log}");
    assert_eq!(switches(&rows), static_switches());
}
