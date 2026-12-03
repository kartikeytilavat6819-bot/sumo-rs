//! Port of microsim/cfmodels/MSCFModel_Wiedemann.{h,cpp} — GENERATED SKELETON (tools/skeleton/gen.py). Replace every todo!() with a faithful translation of the C++ shown above it.
#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    unused_imports,
    unused_variables,
    unreachable_code,
    clippy::all
)]
use super::mscf_model::*;
use crate::prelude::*;
use utils::common::time::{
    accel2speed, delta_t, dist2speed, speed2accel, speed2dist, steps2time, time2steps, ts,
};
use utils::common::to_string::{f64_to_string_default, f64_to_string_prec};

fn wiedemann_finalize_speed(m: &MSCFModel, veh: Ptr<MSVehicle>, vPos: f64) -> f64 {
    cf_cast::<MSCFModel_Wiedemann>(m).finalize_speed(veh, vPos)
}
fn wiedemann_follow_speed(
    m: &MSCFModel,
    veh: Ptr<MSVehicle>,
    speed: f64,
    gap2pred: f64,
    predSpeed: f64,
    predMaxDecel: f64,
    pred: Ptr<MSVehicle>,
    usage: MSCFModel_CalcReason,
) -> f64 {
    cf_cast::<MSCFModel_Wiedemann>(m).follow_speed(
        veh,
        speed,
        gap2pred,
        predSpeed,
        predMaxDecel,
        pred,
        usage,
    )
}
fn wiedemann_stop_speed_2(
    m: &MSCFModel,
    veh: Ptr<MSVehicle>,
    speed: f64,
    gap: f64,
    decel: f64,
    usage: MSCFModel_CalcReason,
) -> f64 {
    cf_cast::<MSCFModel_Wiedemann>(m).stop_speed(veh, speed, gap, decel, usage)
}
fn wiedemann_interaction_gap(m: &MSCFModel, veh: Ptr<MSVehicle>, vL: f64) -> f64 {
    cf_cast::<MSCFModel_Wiedemann>(m).interaction_gap(veh, vL)
}
fn wiedemann_get_secure_gap(
    m: &MSCFModel,
    veh: Ptr<MSVehicle>,
    pred: Ptr<MSVehicle>,
    speed: f64,
    leaderSpeed: f64,
    leaderMaxDecel: f64,
) -> f64 {
    cf_cast::<MSCFModel_Wiedemann>(m).get_secure_gap(veh, pred, speed, leaderSpeed, leaderMaxDecel)
}
fn wiedemann_get_model_id(m: &MSCFModel) -> i32 {
    cf_cast::<MSCFModel_Wiedemann>(m).get_model_id()
}
fn wiedemann_duplicate(m: &MSCFModel, vtype: Ptr<MSVehicleType>) -> Ptr<MSCFModel> {
    cf_cast::<MSCFModel_Wiedemann>(m).duplicate(vtype)
}
fn wiedemann_save_vehicle_variables(
    m: &MSCFModel,
    vars: &MSCFModel_VehicleVariables,
    out: &mut OutputDevice,
) {
    unsafe {
        &*(vars as *const MSCFModel_VehicleVariables as *const MSCFModel_Wiedemann_VehicleVariables)
    }
    .save_state(out, m)
}
fn wiedemann_load_vehicle_variables(
    _m: &MSCFModel,
    vars: &mut MSCFModel_VehicleVariables,
    attrs: &SUMOSAXAttributes,
) {
    unsafe {
        &mut *(vars as *mut MSCFModel_VehicleVariables as *mut MSCFModel_Wiedemann_VehicleVariables)
    }
    .load_state(attrs)
    .unwrap_or_else(|e| panic!("{}", e))
}
fn wiedemann_create_vehicle_variables(m: &MSCFModel) -> Ptr<MSCFModel_VehicleVariables> {
    cf_cast::<MSCFModel_Wiedemann>(m).create_vehicle_variables()
}

/// Virtual table of MSCFModel_Wiedemann: its overrides on top of the MSCFModel default table
pub const WIEDEMANN_VT: MSCFModelVt = MSCFModelVt {
    finalize_speed: wiedemann_finalize_speed,
    follow_speed: wiedemann_follow_speed,
    stop_speed_2: wiedemann_stop_speed_2,
    interaction_gap: wiedemann_interaction_gap,
    get_secure_gap: wiedemann_get_secure_gap,
    get_model_id: wiedemann_get_model_id,
    duplicate: wiedemann_duplicate,
    create_vehicle_variables: wiedemann_create_vehicle_variables,
    save_vehicle_variables: wiedemann_save_vehicle_variables,
    load_vehicle_variables: wiedemann_load_vehicle_variables,
    ..DEFAULT_MSCF_MODEL_VT
};
use utils::common::sumo_vehicle_class::SVC_BICYCLE;

/// C++ `MSCFModel_Wiedemann::D_MAX` static (MSCFModel_Wiedemann.cpp)
pub const D_MAX: f64 = 150.;
const B_MIN_MULT: f64 = 0.;
const B_MIN_ADD: f64 = -1.;
const PRED_DECEL_MULT: f64 = 0.5;
const PRED_DECEL_MULT_EMERGENCY: f64 = 0.55;

/// The Wiedemann Model car-following model
/// C++ class `MSCFModel_Wiedemann` (microsim/cfmodels/MSCFModel_Wiedemann.h)
#[repr(C)]
#[derive(Clone)]
pub struct MSCFModel_Wiedemann {
    /// C++ base class `MSCFModel`
    pub base: MSCFModel,
    /// The driver's security parameter // also 'ZF1'
    pub mySecurity: f64,
    /// The driver's estimation parameter // also 'ZF2'
    pub myEstimation: f64,
    /// the minimum front-bumper to front-bumper distance when standing
    pub myAX: f64,
    /// perception threshold modifier
    pub myCX: f64,
    /// The vehicle's minimum acceleration [m/s^2] // also b_null
    pub myMinAccel: f64,
    /// The maximum deceleration when approaching
    pub myMaxApproachingDecel: f64,
    /// VISSIM W74 following behavior (Some when vissimW74 param is true)
    pub vissimBehavior: Option<vissim_w74::FollowingBehavior>,
    /// Use the translated VISSIM acceleration step (experimental).
    pub vissimFull: bool,
    /// Use the composed `vissim_w74::full_model::decide` path for longitudinal
    /// acceleration (experimental, needs vissimW74).
    pub vissimFullModel: bool,
    /// Let `vissim_w74` answer `MSLCM_LC2013::wantsChange` (experimental, needs vissimW74).
    pub vissimLaneChange: bool,
}

/// `sumo_adapters::SumoEnv` adapter: the unported network path (slot-13 codes 0-2)
/// falls back to SUMO's Wiedemann acceleration. Longitudinal inputs and (from
/// `MSLCM_LC2013::wantsChange`) the lane-change gap-acceptance input are sent.
struct WiedemannNetwork<G: FnMut() -> f64> {
    fallback: G,
    /// Winner ALC input for the adjacent rear vehicle; `None` skips the gap check.
    gap: Option<vissim_w74::lane_change_gap::GapAcceptInput>,
}

impl<G: FnMut() -> f64> vissim_w74::full_model::Network for WiedemannNetwork<G> {
    fn longitudinal_fallback(&mut self) -> f64 {
        (self.fallback)()
    }
    fn evaluate_gap(
        &mut self,
        _: &vissim_w74::priority_real::ConflictMarker,
        _: u64,
        key: u64,
    ) -> vissim_w74::priority_real::GapEval {
        // shortcut: no priority input is sent (SUMO's MSLink logic decides junctions); an
        // infinite gap never blocks. Upgrade when foe links are mapped to conflict markers.
        vissim_w74::priority_real::GapEval {
            gap_a: f64::MAX,
            gap_b: f64::MAX,
            item_value: key,
            writes: vec![],
        }
    }
}

impl<G: FnMut() -> f64> vissim_w74::sumo_adapters::SumoEnv for WiedemannNetwork<G> {
    // shortcut: no conflict-area input is sent (SUMO's MSLink logic decides junctions); the
    // four conflict callbacks answer "proceed / don't yield". Upgrade when MSLink foes are
    // mapped to `SumoConflict`.
    fn merging_has_right_of_way(&mut self) -> bool {
        true
    }
    fn merging_yield(&mut self) -> bool {
        false
    }
    fn crossing_state5_case0(&mut self) -> vissim_w74::conflict_handlers::ConflictResult {
        vissim_w74::conflict_handlers::ConflictResult {
            flag: true,
            gap_0x08: None,
            gap_0x18: None,
        }
    }
    fn crossing_state5_dc90(&mut self) -> bool {
        false
    }
    fn gap_accept_input(
        &mut self,
        _: vissim_w74::lane_change::Direction,
    ) -> Option<vissim_w74::lane_change_gap::GapAcceptInput> {
        self.gap
    }
}

/// Virtual table of MSCFModel_Wiedemann: its overrides on top of the MSCFModel table
impl std::ops::Deref for MSCFModel_Wiedemann {
    type Target = MSCFModel;
    fn deref(&self) -> &MSCFModel {
        &self.base
    }
}
impl std::ops::DerefMut for MSCFModel_Wiedemann {
    fn deref_mut(&mut self) -> &mut MSCFModel {
        &mut self.base
    }
}

// C++ static members of MSCFModel_Wiedemann (port as module-level statics, see AGENTS.md):
//   static const double MSCFModel_Wiedemann::D_MAX;

impl MSCFModel_Wiedemann {
    /// C++: `void MSCFModel_Wiedemann::MSCFModel_Wiedemann(const MSVehicleType *)`
    /// Constructor
    // MSCFModel_Wiedemann::MSCFModel_Wiedemann(const MSVehicleType* vtype) :
    //     MSCFModel(vtype),
    //     mySecurity(vtype->getParameter().getCFParam(SUMO_ATTR_CF_WIEDEMANN_SECURITY, 0.5)),
    //     myEstimation(vtype->getParameter().getCFParam(SUMO_ATTR_CF_WIEDEMANN_ESTIMATION, 0.5)),
    //     myAX(vtype->getLength() + 1. + 2. * mySecurity),
    //     myCX(25. *(1. + mySecurity + myEstimation)),
    //     myMinAccel(0.2 * myAccel),
    //     myMaxApproachingDecel((myDecel + myEmergencyDecel) / 2) {
    //     // Wiedemann does not drive very precise and may violate minGap on occasion
    //     myCollisionMinGapFactor = vtype->getParameter().getCFParam(SUMO_ATTR_COLLISION_MINGAP_FACTOR, 0.1);
    // }
    #[allow(unused_variables)]
    pub fn new(vtype: Ptr<MSVehicleType>) -> Self {
        let p = vtype.get_parameter();
        let mySecurity = p.get_cf_param(SUMO_ATTR_CF_WIEDEMANN_SECURITY, 0.5);
        let myEstimation = p.get_cf_param(SUMO_ATTR_CF_WIEDEMANN_ESTIMATION, 0.5);
        let collisionMinGapFactor = p.get_cf_param(SUMO_ATTR_COLLISION_MINGAP_FACTOR, 0.1);
        let vtypeLength = vtype.get_length();
        // Wiedemann does not drive very precise and may violate minGap on occasion
        let mut base = MSCFModel::new(vtype);
        base.vt = &WIEDEMANN_VT;
        base.myCollisionMinGapFactor = collisionMinGapFactor;
        let myAX = vtypeLength + 1. + 2. * mySecurity;
        let myCX = 25. * (1. + mySecurity + myEstimation);
        let myMinAccel = 0.2 * base.myAccel;
        let myMaxApproachingDecel = (base.myDecel + base.myEmergencyDecel) / 2.;
        // VISSIM W74 following behavior
        let vissimW74 =
            utils::common::string_utils::to_bool(&p.get_parameter("vissimW74", "false"))
                .unwrap_or_else(|e| panic!("{}", e));
        let vissimBehavior = if vissimW74 {
            Some(vissim_w74::FollowingBehavior {
                ax: p.get_double("w74ax", 2.0),
                speed_coef: p.get_double("w74bxMult", 3.0),
                const_term: p.get_double("w74bxAdd", 2.0),
            })
        } else {
            None
        };
        let vissimFull =
            utils::common::string_utils::to_bool(&p.get_parameter("vissimW74Full", "false"))
                .unwrap_or_else(|e| panic!("{}", e));
        let vissimFullModel =
            utils::common::string_utils::to_bool(&p.get_parameter("vissimW74FullModel", "false"))
                .unwrap_or_else(|e| panic!("{}", e));
        let vissimLaneChange =
            utils::common::string_utils::to_bool(&p.get_parameter("vissimW74LaneChange", "false"))
                .unwrap_or_else(|e| panic!("{}", e));
        let mut this = MSCFModel_Wiedemann {
            base,
            mySecurity,
            myEstimation,
            myAX,
            myCX,
            myMinAccel,
            myMaxApproachingDecel,
            vissimBehavior,
            vissimFull,
            vissimFullModel,
            vissimLaneChange,
        };
        this.base.vt = &WIEDEMANN_VT;
        this
    }

    /// C++: `void MSCFModel_Wiedemann::~MSCFModel_Wiedemann() noexcept` [virtual]
    /// Destructor
    // MSCFModel_Wiedemann::~MSCFModel_Wiedemann() {}
    #[allow(unused_variables)]
    pub fn drop_(&mut self) {
        // C++ destructor is trivial: no owned resources to release
    }

    /// C++: `double MSCFModel_Wiedemann::finalizeSpeed(MSVehicle *const, double) const` [const, virtual]
    /// Applies interaction with stops and lane changing model influences
    // double
    // MSCFModel_Wiedemann::finalizeSpeed(MSVehicle* const veh, double vPos) const {
    //     const double vNext = MSCFModel::finalizeSpeed(veh, vPos);
    //     VehicleVariables* vars = (VehicleVariables*)veh->getCarFollowVariables();
    //     vars->accelSign = vNext > veh->getSpeed() ? 1. : -1.;
    //     return vNext;
    // }
    #[allow(unused_variables)]
    pub fn finalize_speed(&self, veh: Ptr<MSVehicle>, vPos: f64) -> f64 {
        let vNext = self.base.finalize_speed_base(veh, vPos);
        let vars =
            Ptr::from_raw(veh.get_car_follow_variables().as_raw()
                as *mut MSCFModel_Wiedemann_VehicleVariables);
        vars.m().accelSign = if vNext > veh.get_speed() { 1. } else { -1. };
        vNext
    }

    /// C++: `double MSCFModel_Wiedemann::followSpeed(const MSVehicle *const, double, double, double, double, const MSVehicle *const, const CalcReason) const` [const, virtual]
    /// Computes the vehicle's safe speed (no dawdling)
    // double
    // MSCFModel_Wiedemann::followSpeed(const MSVehicle* const veh, double /* speed */, double gap2pred, double predSpeed, double /*predMaxDecel*/, const MSVehicle* const pred, const CalcReason /*usage*/) const {
    //     return _v(veh, predSpeed, gap2pred, pred != nullptr ? pred->getAcceleration() : 0);
    // }
    #[allow(unused_variables)]
    pub fn follow_speed(
        &self,
        veh: Ptr<MSVehicle>,
        speed: f64,
        gap2pred: f64,
        predSpeed: f64,
        predMaxDecel: f64,
        pred: Ptr<MSVehicle>,
        usage: MSCFModel_CalcReason,
    ) -> f64 {
        if self.vissimFullModel && !pred.is_null() {
            let fallback = || {
                let vnext = self.v(veh, predSpeed, gap2pred, pred.get_acceleration());
                (vnext - veh.get_speed()) / ts()
            };
            let foes = self.vissim_priority_foes(veh);
            if let Some(accel) = self.vissim_full_model_acceleration_prio(
                veh.get_speed(),
                veh.get_max_speed(),
                veh.get_position_on_lane(),
                pred.get_position_on_lane(),
                gap2pred,
                predSpeed,
                fallback,
                foes.as_deref(),
            ) {
                // gap_guard in full_model.rs only keeps the next step's gap >= 0, which is too late to stop
                // within the decel limits (Project1 19_0 collisions); cap by SUMO's stopping-distance-safe speed.
                return min2(
                    max2(0., veh.get_speed() + accel * ts()),
                    self.maximum_safe_follow_speed(gap2pred, speed, predSpeed, predMaxDecel, false),
                );
            }
        }
        if self.vissimFull && !pred.is_null() {
            let fallback = || {
                let vnext = self.v(veh, predSpeed, gap2pred, pred.get_acceleration());
                (vnext - veh.get_speed()) / ts()
            };
            if let Some(accel) = self.vissim_full_model_acceleration(
                veh.get_speed(),
                veh.get_max_speed(),
                veh.get_position_on_lane(),
                pred.get_position_on_lane(),
                gap2pred,
                predSpeed,
                fallback,
            ) {
                let sumo_speed = self.v(
                    veh,
                    predSpeed,
                    gap2pred,
                    if !pred.is_null() {
                        pred.get_acceleration()
                    } else {
                        0.
                    },
                );
                let v_new = max2(0., veh.get_speed() + accel * ts());
                // One-step gap prediction: refuse the VISSIM acceleration if it
                // would leave less than 2 m of net gap.
                let predicted_gap = gap2pred - (v_new - predSpeed) * ts();
                if predicted_gap < 2.0 {
                    let behavior = match self.vissimBehavior.as_ref() {
                        Some(b) => b,
                        None => return sumo_speed,
                    };
                    let params = vissim_w74::controller::ControllerParams {
                        ax: behavior.ax,
                        bx_add: behavior.const_term,
                        bx_mult: behavior.speed_coef,
                        z: 0.5,
                        max_accel: self.myAccel,
                        max_decel: self.myEmergencyDecel,
                        min_gap: 0.5,
                    };
                    let ctrl = vissim_w74::controller::acceleration(
                        &params,
                        veh.get_speed(),
                        veh.get_max_speed(),
                        gap2pred,
                        predSpeed,
                        ts(),
                    );
                    return max2(0., veh.get_speed() + ctrl * ts());
                }
                return v_new;
            }
        }
        self.v(
            veh,
            predSpeed,
            gap2pred,
            if !pred.is_null() {
                pred.get_acceleration()
            } else {
                0.
            },
        )
    }

    /// Longitudinal acceleration through `vissim_w74::sumo_adapters::decide_sumo_step`
    /// (which dispatches via `full_model::decide`); `None` (caller uses SUMO Wiedemann)
    /// when vissimW74 params are missing. Unsupported slot-13 codes call `fallback`.
    #[allow(clippy::too_many_arguments)]
    fn vissim_full_model_acceleration(
        &self,
        speed: f64,
        max_speed: f64,
        pos: f64,
        pred_pos: f64,
        gap2pred: f64,
        predSpeed: f64,
        fallback: impl FnMut() -> f64,
    ) -> Option<f64> {
        self.vissim_full_model_acceleration_prio(
            speed, max_speed, pos, pred_pos, gap2pred, predSpeed, fallback, None,
        )
    }

    /// Foe links of the junction link `veh` approaches, when that link is a minor one
    /// (`!havePriority()` with foes); `None` for major links, no link, or models without
    /// `vissimW74FullModel`. Each foe carries the numerical ids of its approaching vehicles.
    pub fn vissim_priority_foes(
        &self,
        veh: Ptr<MSVehicle>,
    ) -> Option<Vec<vissim_w74::sumo_adapters::SumoFoeLink>> {
        if !self.vissimFullModel {
            return None;
        }
        let next = veh.succ_edge(1);
        if next.is_null() {
            return None;
        }
        let lane = veh.get_lane();
        let link = lane
            .get_link_cont()
            .iter()
            .find(|l| std::ptr::eq(l.get_lane().get_edge() as *const _, next.as_raw() as *const _))?;
        if link.have_priority() || !link.has_foes() {
            return None;
        }
        // determinism: foe links in MSLink::myFoeLinks order, approaching vehicles in numerical-id order (BTreeMap)
        Some(
            link.get_foe_links()
                .iter()
                .map(|foe| vissim_w74::sumo_adapters::SumoFoeLink {
                    // shortcut: marker thresholds are UNPROVEN in priority_real.rs; 0 never blocks, upgrade with the gap eval
                    threshold_b: 0.0,
                    threshold_a: 0.0,
                    link_key: foe.get_index() as u64,
                    approaching: foe.myApproachingVehicles.keys().map(|k| k.0 as u64).collect(),
                })
                .collect(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn vissim_full_model_acceleration_prio(
        &self,
        speed: f64,
        max_speed: f64,
        pos: f64,
        pred_pos: f64,
        gap2pred: f64,
        predSpeed: f64,
        fallback: impl FnMut() -> f64,
        foes: Option<&[vissim_w74::sumo_adapters::SumoFoeLink]>,
    ) -> Option<f64> {
        let mut input =
            self.vissim_sumo_input(speed, max_speed, pos, pred_pos, gap2pred, predSpeed)?;
        input.priority = foes.map(|foes| vissim_w74::sumo_adapters::SumoPriority {
            rule: vissim_w74::priority_real::PriorityRuleInput {
                use_sc_condition: false,
                sc_condition: 0,
                sc_state: 0,
            },
            foes,
        });
        let out = vissim_w74::sumo_adapters::decide_sumo_step(
            input,
            &mut WiedemannNetwork { fallback, gap: None },
        );
        Some(out.longitudinal.acceleration)
    }

    /// Map SUMO follower/leader values onto the adapter input (longitudinal only:
    /// SUMO's Wiedemann has no lane-change/priority/conflict/signal inputs here).
    fn vissim_sumo_input<'a>(
        &self,
        speed: f64,
        _max_speed: f64,
        pos: f64,
        pred_pos: f64,
        gap2pred: f64,
        predSpeed: f64,
    ) -> Option<vissim_w74::sumo_adapters::SumoStepInput<'a, impl Fn(f64) -> f64 + use<'a>>>
    {
        use vissim_w74::sumo_adapters::{SumoLeader, SumoStepInput, SumoVehicle, W74Driver};
        let behavior = self.vissimBehavior.as_ref()?;
        let dt = ts();
        let safe_gap = self.vissim_secure_gap(speed);

        // shortcut: SUMO-to-VISSIM state mapping is approximate; the exact VISSIM state iterator and edge
        // objects (0x180042d40 / 0x180043990) are not ported yet. Decompile hints (state_helpers.md,
        // slot14_layout.md): state[5] is compared with state[0] and enters `(state[5]-state[0])*0.4/state[3]`, so it
        // is a distance ("total"), and state[1] is a "gap"; but no formula for either is decompiled. Tried with
        // tools/vissim/queue_start_check.py (seeds 1 2, FullModel pos 2 / pos 3 delay - VISSIM, base +1.0 / +2.6 s):
        // state[5] = state[0] +0.6 / +2.45 s (but then slot 13 always takes code 4, the fallback is unreachable);
        // state[1] = distance - safe_gap or gap2pred, state[3] = 1, state[4] = 1: queues stall (pos 2 +4.7..+6.2 s).
        // None is derivable from the decompile, so the mapping is unchanged. Upgrade when those helpers are ported.
        let state = [
            gap2pred + self.myType.get_length(),
            speed - predSpeed,
            safe_gap,
            if dt > 0. { dt } else { 1.0 },
            0.0,
            predSpeed,
            gap2pred,
        ];

        Some(SumoStepInput {
            vehicle: SumoVehicle {
                pos,
                // W74 min_acceleration = -emergency decel (kept from the direct path).
                decel: self.myEmergencyDecel,
                emergency_decel: self.myEmergencyDecel,
                accel: self.myAccel,
                // only read by lane-change inputs, which are not sent
                lane_index: 0,
            },
            leader: SumoLeader {
                pos: pred_pos,
                speed: predSpeed,
                vehicle_type: 1,
            },
            driver: W74Driver {
                behavior_flag: true,
                vehicle_params: (behavior.ax, behavior.const_term),
                state,
                value_callback: move |_| safe_gap,
                callback_context: 0.0,
                direction_flag: 0,
                zs: 1.0,
                recovery_flag: false,
            },
            // shortcut: CDrivingBehavior+0xa8 is taken as LookAheadDistMax (250 m, Project1.inpx default), not read per behaviour; upgrade when the attribute is read from the scenario.
            speed_limit: 250.0,
            lane_change: None,
            priority: None,
            conflict: None,
            signal: None,
            sim_time: 0.0,
        })
    }

    /// C++: `double MSCFModel_Wiedemann::stopSpeed(const MSVehicle *const, const double, double, double, const CalcReason) const` [const, virtual]
    /// Computes the vehicle's safe speed for approaching a non-moving obstacle (no dawdling)
    // double
    // MSCFModel_Wiedemann::stopSpeed(const MSVehicle* const veh, const double speed, double gap, double decel, const CalcReason /*usage*/) const {
    //     /* Wiedemann does not handle approaching junctions or stops very well:
    //      * regime approaching() fails when dv = 0 (i.e. a vehicle inserted with speed 0 does not accelerate to reach a stop)
    //      * for dv ~ 0 the standard decision tree will switch to following() which
    //      * does a lousy job of closing in on a stop / junction
    //      * hence we borrow from Krauss here
    //      */
    //     return MIN2(maximumSafeStopSpeed(gap, decel, speed, false, veh->getActionStepLengthSecs()), maxNextSpeed(speed, veh));
    // }
    #[allow(unused_variables)]
    pub fn stop_speed(
        &self,
        veh: Ptr<MSVehicle>,
        speed: f64,
        gap: f64,
        decel: f64,
        usage: MSCFModel_CalcReason,
    ) -> f64 {
        // Wiedemann does not handle approaching junctions or stops very well, so it borrows the Krauss stop logic
        min2(
            self.maximum_safe_stop_speed(
                gap,
                decel,
                speed,
                false,
                veh.get_action_step_length_secs(),
                true,
            ),
            self.max_next_speed(speed, veh),
        )
    }

    /// C++: `double MSCFModel_Wiedemann::interactionGap(const MSVehicle *const, double) const` [const, virtual]
    /// Returns the maximum gap at which an interaction between both vehicles occurs
    // double
    // MSCFModel_Wiedemann::interactionGap(const MSVehicle* const, double vL) const {
    //     UNUSED_PARAMETER(vL);
    //     return D_MAX;
    // }
    #[allow(unused_variables)]
    pub fn interaction_gap(&self, arg0: Ptr<MSVehicle>, vL: f64) -> f64 {
        D_MAX
    }

    /// C++: `double MSCFModel_Wiedemann::getSecureGap(const MSVehicle *const, const MSVehicle *const, const double, const double, const double) const` [const, virtual]
    /// Returns the minimum gap to reserve if the leader is braking at maximum (>=0)
    // double
    // MSCFModel_Wiedemann::getSecureGap(const MSVehicle* const veh, const MSVehicle* const pred, const double speed, const double leaderSpeed, const double leaderMaxDecel) const {
    //     const double bx = (1 + 7 * mySecurity) * sqrt(speed);
    //     const double abx = myAX + bx - myType->getLength(); // abx is the brutto gap
    //     return MAX2(abx, MSCFModel::getSecureGap(veh, pred, speed, leaderSpeed, leaderMaxDecel));
    // }
    #[allow(unused_variables)]
    pub fn get_secure_gap(
        &self,
        veh: Ptr<MSVehicle>,
        pred: Ptr<MSVehicle>,
        speed: f64,
        leaderSpeed: f64,
        leaderMaxDecel: f64,
    ) -> f64 {
        if self.vissimBehavior.is_some() {
            let translated = self.vissim_secure_gap(speed);
            let bx = (1. + 7. * self.mySecurity) * speed.sqrt();
            let abx = self.myAX + bx - self.myType.get_length(); // abx is the brutto gap
            let base = max2(
                abx,
                self.base
                    .get_secure_gap_base(veh, pred, speed, leaderSpeed, leaderMaxDecel),
            );
            return max2(translated, base);
        }
        let bx = (1. + 7. * self.mySecurity) * speed.sqrt();
        let abx = self.myAX + bx - self.myType.get_length(); // abx is the brutto gap
        max2(
            abx,
            self.base
                .get_secure_gap_base(veh, pred, speed, leaderSpeed, leaderMaxDecel),
        )
    }

    fn vissim_secure_gap(&self, speed: f64) -> f64 {
        let behavior = self
            .vissimBehavior
            .as_ref()
            .expect("vissim_secure_gap called without VISSIM behavior");
        // VISSIM calls ApproximateGrossSafetyDistance(z, v, len, type): the first
        // argument is the per-vehicle safety factor z (default 0.5, same as
        // following_band), the second the speed. Passing speed as z inflated the
        // gap ~4x (simulation_build_mismatch.md §4.5).
        let sd = vissim_w74::approximate_gross_safety_distance(
            0.5,
            speed,
            self.myType.get_length(),
            behavior,
            None,
            1.0,
        );
        sd.max - self.myType.get_length()
    }

    /// W74 answer to `MSLCM_LC2013::wantsChange(laneOffset, ...)` (LCA_* flags, same meaning as
    /// the C++ return value). `None` (caller keeps SUMO's answer) when `vissimW74LaneChange` is
    /// off or `WunschSpwRichtung` wishes no change. `lanes` are the current edge's lanes (SUMO
    /// order).
    #[allow(clippy::too_many_arguments)]
    pub fn vissim_lane_change_state(
        &self,
        lane_offset: i32,
        lane_index: u8,
        pos: f64,
        speed: f64,
        stopped: bool,
        lanes: &[vissim_w74::sumo_adapters::SumoLane],
    ) -> Option<i32> {
        use vissim_w74::sumo_adapters::{SumoLaneChange, SumoVehicle, decide_sumo_lane_change};
        if self.vissimBehavior.is_none() || !self.vissimLaneChange {
            return None;
        }
        let lc = SumoLaneChange {
            lanes,
            // SUMO (non-sublane) changes lanes within one step: no manoeuvre is ongoing.
            ongoing_target: None,
            on_route: true,
            dwelling: stopped,
            tie_dir: 0,
            // FUN_180387760 (vissim_w74::lane_change::reserve) is 0 outside a VISSIM platoon
            // (platooning state +0x14c not in 2..=4). SUMO has no platoons.
            reserve: 0.,
            want_left_flag: false,
            want_right_flag: false,
        };
        let vehicle = SumoVehicle {
            pos,
            decel: self.myDecel,
            emergency_decel: self.myEmergencyDecel,
            accel: self.myAccel,
            lane_index,
        };
        // Lane-change requests never call the longitudinal fallback. No gap check: Winner ALC
        // (0x1801abd00) asserts the ACC model (+0x30 == 4) and W74 is 2.
        // shortcut: VISSIM's non-ALC gap check for W74 is not decompiled, so SUMO's own `blocked`
        // flags decide. Upgrade when it is.
        let mut env = WiedemannNetwork {
            fallback: || 0.0,
            gap: None,
        };
        let d = decide_sumo_lane_change(&vehicle, &lc, &mut env);
        let dir = d.wish.dir as i32;
        if dir == 0 {
            return None;
        }
        if dir != lane_offset {
            // W74 wants the other side: stay, like LC2013 when bestLaneOffset points away.
            return Some(LCA_STAY | LCA_STRATEGIC);
        }
        Some(LCA_STRATEGIC | LCA_URGENT | if dir == 1 { LCA_LEFT } else { LCA_RIGHT })
    }

    /// C++: `int MSCFModel_Wiedemann::getModelID() const` [const, virtual]
    /// Returns the model's name
    // int getModelID() const {
    //         return SUMO_TAG_CF_WIEDEMANN;
    //     }
    #[allow(unused_variables)]
    pub fn get_model_id(&self) -> i32 {
        SUMO_TAG_CF_WIEDEMANN as i32
    }

    /// C++: `MSCFModel * MSCFModel_Wiedemann::duplicate(const MSVehicleType *) const` [const, virtual]
    /// Duplicates the car-following model
    // MSCFModel*
    // MSCFModel_Wiedemann::duplicate(const MSVehicleType* vtype) const {
    //     return new MSCFModel_Wiedemann(vtype);
    // }
    #[allow(unused_variables)]
    pub fn duplicate(&self, vtype: Ptr<MSVehicleType>) -> Ptr<MSCFModel> {
        // shortcut: duplicate() boxes the copy like C++ `new`; the owner must free it once model ownership is ported
        Ptr::from_raw(Box::into_raw(Box::new(MSCFModel_Wiedemann::new(vtype))) as *mut MSCFModel)
    }

    /// C++: `VehicleVariables * MSCFModel_Wiedemann::createVehicleVariables() const` [const, virtual]
    // VehicleVariables* createVehicleVariables() const {
    //         return new VehicleVariables();
    //     }
    #[allow(unused_variables)]
    pub fn create_vehicle_variables(&self) -> Ptr<MSCFModel_VehicleVariables> {
        // shortcut: allocated with Box::into_raw like C++ `new`; the owning vehicle must free it once ported
        Ptr::from_raw(
            Box::into_raw(Box::new(MSCFModel_Wiedemann_VehicleVariables::new()))
                as *mut MSCFModel_VehicleVariables,
        )
    }

    /// Gross `ax` and the `sqrt(v)` coefficient `bx` of the ABX/SDX following band at speed
    /// `v`: `ABX = ax + bx`, `SDX = ax + (2 - estimation) * bx`.
    ///
    /// Plain Wiedemann: `ax = myAX`, `bx = (1 + 7 * mySecurity) * sqrt(v)`.
    /// `vissimW74` (without `vissimW74FullModel`): W74's `ABX = L + ax + (bxAdd + bxMult*z)*sqrt(v)`
    /// with the vType's net standstill distance `ax` and W74's `z`.
    fn following_band(&self, v: f64) -> (f64, f64) {
        match self.vissimBehavior.as_ref() {
            Some(b) if !self.vissimFullModel => {
                // shortcut: z is fixed at W74's mean 0.5; no per-vehicle z is drawn on this path
                let bx = (b.const_term + b.speed_coef * 0.5) * v.sqrt();
                (self.myType.get_length() + b.ax, bx)
            }
            _ => {
                let bx = (1. + 7. * self.mySecurity) * v.sqrt();
                (self.myAX, bx)
            }
        }
    }

    /// C++: `double MSCFModel_Wiedemann::_v(const MSVehicle *, double, double, double) const` [const, private]
    // double
    // MSCFModel_Wiedemann::_v(const MSVehicle* veh, double predSpeed, double gap, double predAccel) const {
    //     const VehicleVariables* vars = (VehicleVariables*)veh->getCarFollowVariables();
    //     const double dx = gap + myType->getLength(); // wiedemann uses brutto gap
    //     const double v = veh->getSpeed();
    //     const double vpref = veh->getMaxSpeed();
    //     const double dv = v - predSpeed;
    //     // desired minimum following distance at low speed difference
    //     const double bx = (1 + 7 * mySecurity) * sqrt(v); // Harding propose a factor of  *.8 here
    //     const double abx = myAX + bx; // Harding propose a factor of  *.8 here
    //     const double ex = 2 - myEstimation; // + RandHelper::randNorm(0.5, 0.15)
    //     const double sdx = myAX + ex * bx; /// the distance at which we drift out of following
    //     const double sdv_root = (dx - myAX) / myCX;
    //     const double sdv = sdv_root * sdv_root;
    //     const double cldv = sdv * ex * ex;
    //     const double opdv = cldv * (-1 - 2 * RandHelper::randNorm(0.5, 0.15, veh->getRNG()));
    //     // D_MAX is too low to brake safely when driving at speeds above 36m/s
    //     const double dmax = MAX2(D_MAX, brakeGap(v, myDecel, 0));
    //     // select the regime, get new acceleration, compute new speed based
    //     double accel;
    //     int branch = 0;
    //     if (dx <= abx) {
    //         accel = emergency(dv, dx, predAccel, v, gap, abx, bx);
    //         branch = 1;
    //     } else if (dx < sdx) {
    //         if (dv > cldv) {
    //             accel = approaching(dv, dx, abx, predAccel);
    //             branch = 2;
    //         } else if (dv > opdv) {
    //             accel = following(vars->accelSign);
    //             branch = 3;
    //         } else {
    //             accel = fullspeed(v, vpref, dx, abx);
    //             branch = 4;
    //         }
    //     } else {
    //         if (dv > sdv && dx < dmax) { //@note other versions have an disjunction instead of conjunction
    //             accel = approaching(dv, dx, abx, predAccel);
    //             branch = 5;
    //         } else {
    //             accel = fullspeed(v, vpref, dx, abx);
    //             branch = 6;
    //         }
    //     }
    //     // since we have hard constraints on accel we may as well use them here
    // #ifdef DEBUG_V
    //     const double rawAccel = accel;
    // #endif
    //     accel = MAX2(MIN2(accel, myAccel), -myEmergencyDecel);
    //     const double vNew = MAX2(0., v + ACCEL2SPEED(accel)); // don't allow negative speeds
    // #ifdef DEBUG_V
    //     if (veh->isSelected() && !MSGlobals::gComputeLC) {
    //         std::cout << SIMTIME << " Wiedemann::_v veh=" << veh->getID()
    //                   << " v=" << v << " pV=" << predSpeed << " pA=" << predAccel << " gap=" << gap
    //                   << " dv=" << dv << " dx=" << dx << " ax=" << myAX << " bx=" << bx << " abx=" << abx
    //                   << " sdx=" << sdx << " sdv=" << sdv << " cldv=" << cldv << " opdv=" << opdv
    //                   << " branch=" << branch << " rawAccel=" << rawAccel
    //                   << " accel=" << accel << " vNew=" << vNew << "\n";
    //     }
    // #else
    //     UNUSED_PARAMETER(branch);
    // #endif
    //     return vNew;
    // }
    #[allow(unused_variables)]
    pub fn v(&self, veh: Ptr<MSVehicle>, predSpeed: f64, gap: f64, predAccel: f64) -> f64 {
        let vars =
            Ptr::from_raw(veh.get_car_follow_variables().as_raw()
                as *mut MSCFModel_Wiedemann_VehicleVariables);
        let dx = gap + self.myType.get_length(); // wiedemann uses brutto gap
        let v = veh.get_speed();
        let vpref = veh.get_max_speed();
        let dv = v - predSpeed;
        // desired minimum following distance at low speed difference
        let (ax, bx) = self.following_band(v); // Harding propose a factor of  *.8 here
        let abx = ax + bx; // Harding propose a factor of  *.8 here
        let ex = 2. - self.myEstimation; // + RandHelper::randNorm(0.5, 0.15)
        let sdx = ax + ex * bx; // the distance at which we drift out of following
        let sdv_root = (dx - self.myAX) / self.myCX;
        let sdv = sdv_root * sdv_root;
        let cldv = sdv * ex * ex;
        let opdv = cldv * (-1. - 2. * veh.get_rng().m().rand_norm(0.5, 0.15));
        // D_MAX is too low to brake safely when driving at speeds above 36m/s
        let dmax = max2(D_MAX, self.brake_gap_2(v, self.myDecel, 0.));
        // select the regime, get new acceleration, compute new speed based
        let mut accel;
        let mut branch = 0;
        if dx <= abx {
            accel = self.emergency(dv, dx, predAccel, v, gap, abx, bx);
            branch = 1;
        } else if dx < sdx {
            if dv > cldv {
                accel = self.approaching(dv, dx, abx, predAccel);
                branch = 2;
            } else if dv > opdv {
                accel = self.following(vars.accelSign);
                branch = 3;
            } else {
                accel = self.fullspeed(v, vpref, dx, abx);
                branch = 4;
            }
        } else {
            if dv > sdv && dx < dmax {
                //@note other versions have an disjunction instead of conjunction
                accel = self.approaching(dv, dx, abx, predAccel);
                branch = 5;
            } else {
                accel = self.fullspeed(v, vpref, dx, abx);
                branch = 6;
            }
        }
        // since we have hard constraints on accel we may as well use them here
        accel = max2(min2(accel, self.myAccel), -self.myEmergencyDecel);
        let vNew = max2(0., v + accel2speed(accel)); // don't allow negative speeds
        let _ = branch; // branch is only used for the debug output in C++
        vNew
    }

    /// C++: `double MSCFModel_Wiedemann::fullspeed(double, double, double, double) const` [const, private]
    /// @{
    // double
    // MSCFModel_Wiedemann::fullspeed(double v, double vpref, double dx, double abx) const {
    //     // maximum acceleration is reduced with increasing speed
    //     double bmax = 0.2 + 0.8 * myAccel * (7 - sqrt(v));
    //     // if veh just drifted out of a 'following' process the acceleration is reduced
    //     double accel = dx <= 2 * abx ? MIN2(myMinAccel, bmax * (dx - abx) / abx) : bmax;
    //     if (v > vpref) {
    //         accel = - accel;
    //     }
    //     return accel;
    // }
    #[allow(unused_variables)]
    pub fn fullspeed(&self, v: f64, vpref: f64, dx: f64, bx: f64) -> f64 {
        // maximum acceleration is reduced with increasing speed
        let bmax = 0.2 + 0.8 * self.myAccel * (7. - v.sqrt());
        // if veh just drifted out of a 'following' process the acceleration is reduced
        let mut accel = if dx <= 2. * bx {
            min2(self.myMinAccel, bmax * (dx - bx) / bx)
        } else {
            bmax
        };
        if v > vpref {
            accel = -accel;
        }
        accel
    }

    /// C++: `double MSCFModel_Wiedemann::following(double) const` [const, private]
    // double
    // MSCFModel_Wiedemann::following(double sign) const {
    //     return myMinAccel * sign;
    // }
    #[allow(unused_variables)]
    pub fn following(&self, sign: f64) -> f64 {
        self.myMinAccel * sign
    }

    /// C++: `double MSCFModel_Wiedemann::approaching(double, double, double, double) const` [const, private]
    // double
    // MSCFModel_Wiedemann::approaching(double dv, double dx, double abx, double predAccel) const {
    //     // there is singularity in the formula. we do the sanity check outside
    //     assert(abx < dx);
    //     // @note: the original model does not have a limit on maximum deceleration here.
    //     // We add this to avoid cascading emergency deceleration
    //     // also, the multiplier on predAccel is always 1 in the original model
    //     return MAX2(0.5 * dv * dv / (abx - dx) + predAccel * PRED_DECEL_MULT, -myMaxApproachingDecel);
    // }
    #[allow(unused_variables)]
    pub fn approaching(&self, dv: f64, dx: f64, abx: f64, predAccel: f64) -> f64 {
        // there is singularity in the formula. we do the sanity check outside
        // @note: the original model does not have a limit on maximum deceleration here.
        // We add this to avoid cascading emergency deceleration
        // also, the multiplier on predAccel is always 1 in the original model
        max2(
            0.5 * dv * dv / (abx - dx) + predAccel * PRED_DECEL_MULT,
            -self.myMaxApproachingDecel,
        )
    }

    /// C++: `double MSCFModel_Wiedemann::emergency(double, double, double, double, double, double, double) const` [const, private]
    // double
    // MSCFModel_Wiedemann::emergency(double dv, double dx, double predAccel, double v, double gap, double abx, double bx) const {
    //     // wiedemann assumes that dx will always be larger than myAX (sumo may
    //     // violate this assumption when crashing (-:
    //     //
    //     // predAccel is called b_(n-1) in the literature and it's multipleir is always 1
    //
    //     if (dx > myAX) {
    //         const double bmin = B_MIN_ADD + B_MIN_MULT * v;
    //         const double accel = (0.5 * dv * dv / (myAX - dx)
    //                               + predAccel * PRED_DECEL_MULT_EMERGENCY
    //                               + bmin * (abx - gap) / bx);
    //         return accel;
    //     } else {
    //         return -myEmergencyDecel;
    //     }
    //
    //     // emergency according to C.Werner
    //     //return -myEmergencyDecel;
    // }
    #[allow(unused_variables)]
    pub fn emergency(
        &self,
        dv: f64,
        dx: f64,
        predAccel: f64,
        v: f64,
        gap: f64,
        abx: f64,
        bx: f64,
    ) -> f64 {
        // wiedemann assumes that dx will always be larger than myAX (sumo may
        // violate this assumption when crashing (-:
        //
        // predAccel is called b_(n-1) in the literature and it's multipleir is always 1
        if dx > self.myAX {
            let bmin = B_MIN_ADD + B_MIN_MULT * v;
            let accel = 0.5 * dv * dv / (self.myAX - dx)
                + predAccel * PRED_DECEL_MULT_EMERGENCY
                + bmin * (abx - gap) / bx;
            accel
        } else {
            -self.myEmergencyDecel
        }
    }

    /// C++: `MSCFModel_Wiedemann & MSCFModel_Wiedemann::operator=(const MSCFModel_Wiedemann &)` [private]
    /// Invalidated assignment operator
    // (no C++ body found: implicit/defaulted or defined elsewhere)
    #[allow(unused_variables)]
    pub fn assign_op(&mut self, s: &MSCFModel_Wiedemann) -> &mut MSCFModel_Wiedemann {
        // C++ implicit copy assignment: copy every member
        *self = s.clone();
        self
    }
}

/// @}
/// C++ class `MSCFModel_Wiedemann::VehicleVariables` (microsim/cfmodels/MSCFModel_Wiedemann.h)
#[repr(C)]
#[derive(Clone)]
pub struct MSCFModel_Wiedemann_VehicleVariables {
    /// C++ base class `MSCFModel::VehicleVariables`
    pub base: MSCFModel_VehicleVariables,
    /// state variable for remembering the drift direction
    pub accelSign: f64,
}

impl std::ops::Deref for MSCFModel_Wiedemann_VehicleVariables {
    type Target = MSCFModel_VehicleVariables;
    fn deref(&self) -> &MSCFModel_VehicleVariables {
        &self.base
    }
}
impl std::ops::DerefMut for MSCFModel_Wiedemann_VehicleVariables {
    fn deref_mut(&mut self) -> &mut MSCFModel_VehicleVariables {
        &mut self.base
    }
}

impl MSCFModel_Wiedemann_VehicleVariables {
    /// C++: `void VehicleVariables::VehicleVariables()`
    // VehicleVariables() : accelSign(1) {}
    #[allow(unused_variables)]
    pub fn new() -> Self {
        MSCFModel_Wiedemann_VehicleVariables {
            base: MSCFModel_VehicleVariables {},
            accelSign: 1.,
        }
    }

    /// C++: `void VehicleVariables::saveState(OutputDevice &, const MSCFModel &) const` [const, virtual]
    /// Saves the vehicle variables
    // void
    // MSCFModel_Wiedemann::VehicleVariables::saveState(OutputDevice& out, const MSCFModel& /*cfm*/) const {
    //     out.openTag(SUMO_TAG_CFM_VARIABLES);
    //     out.writeAttr(SUMO_ATTR_ID, "Wiedemann");
    //     std::ostringstream internals;
    //     internals << accelSign;
    //     out.writeAttr(SUMO_ATTR_STATE, internals.str());
    //     out.closeTag();
    // }
    #[allow(unused_variables)]
    pub fn save_state(&self, out: &mut OutputDevice, cfm: &MSCFModel) {
        out.open_tag_id(SUMO_TAG_CFM_VARIABLES);
        out.write_attr(SUMO_ATTR_ID, "Wiedemann");
        let internals = f64_to_string_default(self.accelSign);
        out.write_attr(SUMO_ATTR_STATE, internals.as_str());
        out.close_tag("");
        let _ = cfm;
    }

    /// C++: `void VehicleVariables::loadState(const SUMOSAXAttributes &)` [virtual]
    /// Loads the state of the vehicle variables from the given description
    // void
    // MSCFModel_Wiedemann::VehicleVariables::loadState(const SUMOSAXAttributes& attrs) {
    //     bool ok = true;
    //     const std::string cfmID = attrs.get<std::string>(SUMO_ATTR_ID, nullptr, ok);
    //     if (cfmID != "Wiedemann") {
    //         throw ProcessError(TLF("incompatible carFollowModel '%' when loading state for Wiedemann", cfmID));
    //     }
    //     std::istringstream bis(attrs.getString(SUMO_ATTR_STATE));
    //     bis >> accelSign;
    // }
    #[allow(unused_variables)]
    pub fn load_state(
        &mut self,
        attrs: &SUMOSAXAttributes,
    ) -> Result<(), utils::common::util_exceptions::ProcessError> {
        let mut ok = true;
        let cfmID: String = attrs.get(SUMO_ATTR_ID, "", &mut ok, true);
        if cfmID != "Wiedemann" {
            return Err(utils::common::util_exceptions::ProcessError::new(format!(
                "incompatible carFollowModel '{}' when loading state for Wiedemann",
                cfmID
            )));
        }
        let state = attrs.get_string(SUMO_ATTR_STATE);
        if let Some(v) = state
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
        {
            self.accelSign = v;
        }
        Ok(())
    }
}

#[cfg(test)]
mod vissim_w74_tests {
    use super::*;

    #[test]
    fn normalized_mode_vissim_behavior_none() {
        let vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        let model = MSCFModel_Wiedemann::new(vtype);
        assert!(model.vissimBehavior.is_none());
    }

    #[test]
    fn vissim_mode_reads_params() {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        vtp.set_parameter("vissimW74", "true");
        vtp.set_parameter("w74ax", "2.0");
        vtp.set_parameter("w74bxAdd", "2.0");
        vtp.set_parameter("w74bxMult", "3.0");
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        let model = MSCFModel_Wiedemann::new(vtype);
        let b = model.vissimBehavior.unwrap();
        assert_eq!(b.ax, 2.0);
        assert_eq!(b.const_term, 2.0);
        assert_eq!(b.speed_coef, 3.0);
    }

    #[test]
    fn vissim_full_flag_is_opt_in() {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        vtp.set_parameter("vissimW74", "true");
        vtp.set_parameter("vissimW74Full", "true");
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        assert!(MSCFModel_Wiedemann::new(vtype).vissimFull);

        let vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        assert!(!MSCFModel_Wiedemann::new(vtype).vissimFull);
    }

    fn full_model_vtype(full_model: bool, w74: bool) -> MSCFModel_Wiedemann {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        if w74 {
            vtp.set_parameter("vissimW74", "true");
        }
        if full_model {
            vtp.set_parameter("vissimW74FullModel", "true");
        }
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        MSCFModel_Wiedemann::new(vtype)
    }

    #[test]
    fn vissim_full_model_flag_is_opt_in() {
        let m = full_model_vtype(true, true);
        assert!(m.vissimFullModel);
        assert!(!m.vissimFull);
        assert!(!full_model_vtype(false, true).vissimFullModel);
    }

    /// Project1 seed 1, lane 19_0: flow_10.3 at 12.382 m/s, 9.371 m behind the stopped flow_10.1.
    /// Replays follow_speed's FullModel arithmetic: without the safe-speed cap the gap goes negative.
    #[test]
    fn vissim_full_model_cap_keeps_gap_to_stopped_leader() {
        let m = full_model_vtype(true, true);
        let dt = ts();
        let run = |capped: bool| {
            let (mut v, mut gap, mut min_gap) = (12.382_f64, 9.371_f64, f64::INFINITY);
            for _ in 0..200 {
                let a = m
                    .vissim_full_model_acceleration(v, 16.11, 0.0, gap, gap, 0.0, || 0.0)
                    .unwrap();
                let mut vn = max2(0., v + a * dt);
                if capped {
                    vn = min2(vn, m.maximum_safe_follow_speed(gap, v, 0.0, m.myDecel, false));
                }
                gap -= vn * dt;
                min_gap = min_gap.min(gap);
                v = vn;
            }
            min_gap
        };
        assert!(run(false) < 0.0);
        assert!(run(true) >= 0.0);
    }

    #[test]
    fn vissim_full_model_matches_step() {
        let m = full_model_vtype(true, true);
        let (s, ms, p, pp, g, ps) = (10.0, 13.9, 50.0, 80.0, 25.0, 8.0);
        let i = m.vissim_sumo_input(s, ms, p, pp, g, ps).unwrap();
        let direct = vissim_w74::step::step(
            vissim_w74::sumo_adapters::step_inputs(&i.vehicle, &i.leader, i.driver, i.speed_limit),
            || -1.25,
        );
        let got = m
            .vissim_full_model_acceleration(s, ms, p, pp, g, ps, || -1.25)
            .unwrap();
        assert_eq!(got, direct.acceleration);
    }

    #[test]
    fn vissim_full_model_matches_full_model_decide() {
        use vissim_w74::full_model::{Decision, Request, decide};
        let m = full_model_vtype(true, true);
        let (s, ms, p, pp, g, ps) = (10.0, 13.9, 50.0, 80.0, 25.0, 8.0);
        let i = m.vissim_sumo_input(s, ms, p, pp, g, ps).unwrap();
        let inputs =
            vissim_w74::sumo_adapters::step_inputs(&i.vehicle, &i.leader, i.driver, i.speed_limit);
        let Decision::Longitudinal(out) = decide(
            Request::Longitudinal(inputs),
            &mut WiedemannNetwork { fallback: || -1.25, gap: None },
        ) else {
            panic!("expected longitudinal decision")
        };
        assert_eq!(
            m.vissim_full_model_acceleration(s, ms, p, pp, g, ps, || -1.25),
            Some(out.acceleration)
        );
    }

    #[test]
    fn vissim_sumo_input_keeps_direct_step_mapping() {
        let m = full_model_vtype(true, true);
        let i = m.vissim_sumo_input(10.0, 13.9, 50.0, 80.0, 25.0, 8.0).unwrap();
        let si = vissim_w74::sumo_adapters::step_inputs(&i.vehicle, &i.leader, i.driver, i.speed_limit);
        // Same W74 fields the removed direct path built.
        assert_eq!(si.subject.min_acceleration, -m.myEmergencyDecel);
        assert_eq!((si.subject.route_coord, si.other.route_coord), (50.0, 80.0));
        assert_eq!((si.other.speed, si.other.vehicle_type), (8.0, 1));
        assert_eq!((si.speed_limit, si.max_accel), (250.0, m.myAccel));
        assert_eq!(si.state[6], 25.0);
        assert_eq!((si.state[1], si.state[5]), (2.0, 8.0));
        assert!(si.behavior_flag && !si.recovery_flag);
        assert!(i.lane_change.is_none() && i.priority.is_none());
        assert!(i.conflict.is_none() && i.signal.is_none());
    }

    #[test]
    fn vissim_full_model_falls_back_without_w74_params() {
        // vissimW74FullModel without vissimW74: no behavior params, caller uses SUMO Wiedemann.
        let m = full_model_vtype(true, false);
        assert!(m.vissimBehavior.is_none());
        assert_eq!(
            m.vissim_full_model_acceleration(10.0, 13.9, 50.0, 80.0, 25.0, 8.0, || 0.0),
            None
        );
    }

    #[test]
    fn vissim_full_model_unsupported_uses_sumo_fallback() {
        // A gap beyond speed_limit (+0xa8 = 250 m) selects slot-13's code-0 unsupported path.
        let m = full_model_vtype(true, true);
        let mut calls = 0;
        let got = m.vissim_full_model_acceleration(10.0, 13.9, 50.0, 350.0, 300.0, 8.0, || {
            calls += 1;
            -0.5
        });
        assert_eq!(got, Some(-0.5));
        assert_eq!(calls, 1);
    }

    #[test]
    fn vissim_secure_gap_value() {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        vtp.set_parameter("vissimW74", "true");
        vtp.set_parameter("w74ax", "2.0");
        vtp.set_parameter("w74bxAdd", "2.0");
        vtp.set_parameter("w74bxMult", "3.0");
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        let model = MSCFModel_Wiedemann::new(vtype);
        // z = 0.5: min = 2z + ax - 1 = 2, comfort = (bxAdd + bxMult*z)*sqrt(v)
        let gap = model.vissim_secure_gap(10.0);
        assert!(
            (gap - (2.0 + 3.5 * 10.0_f64.sqrt())).abs() <= 1e-12,
            "gap {gap}"
        );
    }

    /// A length-5 m passenger vType, with or without `vissimW74` and its default W74 params.
    fn band_model(w74: bool) -> MSCFModel_Wiedemann {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        vtp.length = 5.0;
        if w74 {
            vtp.set_parameter("vissimW74", "true");
            vtp.set_parameter("w74ax", "2.0");
            vtp.set_parameter("w74bxAdd", "2.0");
            vtp.set_parameter("w74bxMult", "3.0");
        }
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        MSCFModel_Wiedemann::new(vtype)
    }

    fn band_abx(m: &MSCFModel_Wiedemann, v: f64) -> f64 {
        let (ax, bx) = m.following_band(v);
        ax + bx
    }

    #[test]
    fn vissim_following_band_uses_w74_sqrt_term() {
        // W74 ABX = L + ax + (bxAdd + bxMult*z)*sqrt(v), z = 0.5: 5 + 2 + 3.5*sqrt(14) = 20.096
        let abx = band_abx(&band_model(true), 14.0);
        assert_eq!(abx, 5.0 + 2.0 + 3.5 * 14.0_f64.sqrt());
        // FullModel keeps its own path: the band stays SUMO's.
        assert_eq!(band_abx(&full_model_vtype(true, true), 14.0), 7.0 + 4.5 * 14.0_f64.sqrt());
    }

    #[test]
    fn plain_following_band_keeps_wiedemann_security_term() {
        // myAX + (1 + 7*security)*sqrt(v), security 0.5: 7 + 4.5*sqrt(14) = 23.837
        let abx = band_abx(&band_model(false), 14.0);
        assert_eq!(abx, 7.0 + 4.5 * 14.0_f64.sqrt());
    }

    fn w74_model(params: &[(&str, &str)]) -> MSCFModel_Wiedemann {
        let mut vtp = SUMOVTypeParameter::new(
            "passenger",
            utils::common::sumo_vehicle_class::SVC_PASSENGER,
        );
        for (k, v) in params {
            vtp.set_parameter(k, v);
        }
        let vtype = Ptr::from_mut(Box::leak(Box::new(MSVehicleType::new(&vtp))));
        MSCFModel_Wiedemann::new(vtype)
    }

    /// Secure gap through the MSCFModel vtable, as lane-change models call it.
    fn dispatched_gap(m: &MSCFModel_Wiedemann, speed: f64) -> f64 {
        m.base.get_secure_gap(Ptr::null(), Ptr::null(), speed, speed, 4.5)
    }

    #[test]
    fn w74_params_change_dispatched_secure_gap() {
        // The dispatched gap is max(W74 safety distance, Wiedemann band, brake base).
        // W74 safety distance at z = 0.5 is `ax + (bxMult*0.5 + bxAdd)*sqrt(v)`;
        // the Wiedemann band (abx, length cancels) is `2 + 4.5*sqrt(v)`.
        let sqrt10 = 10.0_f64.sqrt();
        let band = 2.0 + 4.5 * sqrt10;
        let expect = |ax: f64, bx_add: f64, bx_mult: f64| {
            max2(band, ax + (bx_mult * 0.5 + bx_add) * sqrt10)
        };
        let base = [("vissimW74", "true"), ("w74ax", "2.0"), ("w74bxAdd", "2.0"), ("w74bxMult", "3.0")];
        assert_eq!(dispatched_gap(&w74_model(&base), 10.0), expect(2.0, 2.0, 3.0));
        let with = |k: &str, v: &str| {
            let mut p = base.to_vec();
            p.retain(|(pk, _)| *pk != k);
            p.push((k, v));
            dispatched_gap(&w74_model(&p), 10.0)
        };
        assert_eq!(with("w74ax", "5.0"), expect(5.0, 2.0, 3.0));
        assert_eq!(with("w74bxAdd", "6.0"), expect(2.0, 6.0, 3.0));
        assert_eq!(with("w74bxMult", "4.0"), expect(2.0, 2.0, 4.0));
        assert!(with("w74bxAdd", "6.0") > dispatched_gap(&w74_model(&base), 10.0));
    }

    #[test]
    fn plain_wiedemann_secure_gap_ignores_w74_params() {
        let plain = dispatched_gap(&w74_model(&[]), 10.0);
        let ignored = dispatched_gap(&w74_model(&[("w74ax", "9.0"), ("w74bxMult", "9.0")]), 10.0);
        assert_eq!(plain, ignored);
        assert!(plain < 53.0);
    }

    /// Lane 0 ends at 300 m (turn-off), lane 1 continues. W74 wishes left once
    /// `pos > pos_limit - reserve`: pos_limit = 300 - lnChgDist 200, reserve 0 outside a platoon.
    fn weave_lanes() -> [vissim_w74::sumo_adapters::SumoLane; 2] {
        let l = |best_length| vissim_w74::sumo_adapters::SumoLane {
            allowed: true,
            change_left: true,
            change_right: true,
            best_length,
            leave_by: vissim_w74::sumo_adapters::sumo_pos_limit(best_length),
        };
        [l(300.0), l(2000.0)]
    }

    #[test]
    fn vissim_lane_change_is_opt_in() {
        let lanes = weave_lanes();
        for m in [w74_model(&[]), w74_model(&[("vissimW74", "true")])] {
            assert!(!m.vissimLaneChange);
            assert_eq!(m.vissim_lane_change_state(1, 0, 250.0, 10.0, false, &lanes), None);
        }
        // needs vissimW74 for the behaviour parameters
        let m = w74_model(&[("vissimW74LaneChange", "true")]);
        assert_eq!(m.vissim_lane_change_state(1, 0, 250.0, 10.0, false, &lanes), None);
    }

    #[test]
    fn vissim_lane_change_answer_comes_from_w74() {
        let m = w74_model(&[("vissimW74", "true"), ("vissimW74LaneChange", "true")]);
        let lanes = weave_lanes();
        let ask = |offset, pos| m.vissim_lane_change_state(offset, 0, pos, 10.0, false, &lanes);
        // WunschSpwRichtung threshold 100 - 0: no wish up to 100 m, SUMO keeps its answer.
        assert_eq!(ask(1, 50.0), None);
        assert_eq!(ask(1, 100.0), None);
        let want_left = LCA_LEFT | LCA_STRATEGIC | LCA_URGENT;
        assert_eq!(ask(1, 100.5), Some(want_left));
        assert_eq!(ask(1, 250.0), Some(want_left));
        // Asked about the other side: stay.
        assert_eq!(ask(-1, 100.5), Some(LCA_STAY | LCA_STRATEGIC));
        // Stopped at a stop (dwelling): W74 never wishes.
        assert_eq!(m.vissim_lane_change_state(1, 0, 100.5, 10.0, true, &lanes), None);
    }
}
