//! W74 slot-13 priority input from SUMO's `MSLink` state (`MSCFModel_Wiedemann::vissim_priority_foes`).
//!
//! Two-edge-pair priority junction `C` without internal lanes: `WC -> CE` is the major road (link
//! state 'M'), `SC -> CN` the minor road (state 'm') with the major link as its only foe.

use sumo_core::libsumo::simulation::Simulation;
use sumo_core::microsim::cfmodels::mscf_model_wiedemann::MSCFModel_Wiedemann;
use sumo_core::microsim::ms_net::MSNet;
use sumo_core::microsim::ms_vehicle::MSVehicle;
use utils::common::ptr::Ptr;

const NET: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<net version="1.20" junctionCornerDetail="5" limitTurnSpeed="5.50">
    <location netOffset="0.00,0.00" convBoundary="0.00,0.00,200.00,200.00" origBoundary="0.00,0.00,200.00,200.00" projParameter="!"/>
    <edge id="WC" from="W" to="C" priority="2">
        <lane id="WC_0" index="0" speed="13.89" length="96.80" shape="0.00,98.40 96.80,98.40"/>
    </edge>
    <edge id="CE" from="C" to="E" priority="2">
        <lane id="CE_0" index="0" speed="13.89" length="96.80" shape="103.20,98.40 200.00,98.40"/>
    </edge>
    <edge id="SC" from="S" to="C" priority="1">
        <lane id="SC_0" index="0" speed="13.89" length="96.80" shape="101.60,0.00 101.60,96.80"/>
    </edge>
    <edge id="CN" from="C" to="N" priority="1">
        <lane id="CN_0" index="0" speed="13.89" length="96.80" shape="101.60,103.20 101.60,200.00"/>
    </edge>
    <junction id="C" type="priority" x="100.00" y="100.00" incLanes="WC_0 SC_0" intLanes="" shape="96.80,103.20 103.20,103.20 103.20,96.80 96.80,96.80">
        <request index="0" response="00" foes="10" cont="0"/>
        <request index="1" response="10" foes="10" cont="0"/>
    </junction>
    <junction id="W" type="dead_end" x="0.00" y="100.00" incLanes="" intLanes="" shape="0.00,100.00 0.00,96.80"/>
    <junction id="E" type="dead_end" x="200.00" y="100.00" incLanes="CE_0" intLanes="" shape="200.00,96.80 200.00,100.00"/>
    <junction id="S" type="dead_end" x="100.00" y="0.00" incLanes="" intLanes="" shape="100.00,0.00 103.20,0.00"/>
    <junction id="N" type="dead_end" x="100.00" y="200.00" incLanes="CN_0" intLanes="" shape="103.20,200.00 100.00,200.00"/>
    <connection from="WC" to="CE" fromLane="0" toLane="0" linkIndex="0" dir="s" state="M"/>
    <connection from="SC" to="CN" fromLane="0" toLane="0" linkIndex="1" dir="s" state="m"/>
</net>
"#;

const ROUTES: &str = r#"<routes>
    <vType id="w74" carFollowModel="Wiedemann" accel="2.6" decel="4.5" sigma="0" length="5" minGap="2.5">
        <param key="vissimW74" value="true"/>
        <param key="vissimW74FullModel" value="true"/>
    </vType>
    <vType id="plain" carFollowModel="Wiedemann" accel="2.6" decel="4.5" sigma="0" length="5" minGap="2.5"/>
    <route id="we" edges="WC CE"/>
    <route id="sn" edges="SC CN"/>
    <vehicle id="major" type="w74" route="we" depart="0" departSpeed="0"/>
    <vehicle id="minor" type="w74" route="sn" depart="0" departSpeed="0"/>
    <vehicle id="minor_plain" type="plain" route="sn" depart="5" departSpeed="0"/>
</routes>
"#;

fn model(veh: Ptr<MSVehicle>) -> &'static MSCFModel_Wiedemann {
    // MSCFModel is the first field of the #[repr(C)] MSCFModel_Wiedemann
    unsafe { &*(veh.get_car_follow_model() as *const _ as *const MSCFModel_Wiedemann) }
}

fn vehicle(id: &str) -> Ptr<MSVehicle> {
    let v = MSNet::get_instance().m().get_vehicle_control().get_vehicle(id);
    assert!(!v.is_null(), "vehicle {id} not inserted");
    v.cast::<MSVehicle>()
}

#[test]
fn minor_road_gets_priority_input_major_does_not() {
    let dir = std::env::temp_dir().join("sumo_core_wiedemann_priority_input");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("net.net.xml"), NET).unwrap();
    std::fs::write(dir.join("routes.rou.xml"), ROUTES).unwrap();
    let p = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let args: Vec<String> = ["-n", &p("net.net.xml"), "-r", &p("routes.rou.xml"), "--no-step-log", "true", "--seed", "42"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    Simulation::load(&args);
    assert!(Simulation::is_loaded());
    for _ in 0..6 {
        Simulation::step(0.0);
    }

    let minor = vehicle("minor");
    let major = vehicle("major");
    let plain = vehicle("minor_plain");

    // minor-road vehicle: priority input present, one foe (the major link)
    let foes = model(minor).vissim_priority_foes(minor).expect("minor link must produce priority input");
    assert_eq!(foes.len(), 1, "{foes:?}");
    // major-road vehicle: none
    assert!(model(major).vissim_priority_foes(major).is_none());
    // vType without vissimW74FullModel: none, even on the minor road
    assert!(model(plain).vissim_priority_foes(plain).is_none());

    Simulation::close("test done");
}
