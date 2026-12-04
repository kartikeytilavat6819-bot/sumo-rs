//! Determinism regression test for a single-lane W74 platoon driven through the public API
//! (`sumo_adapters::step_inputs` -> `step::step`, `desired_distance`, `z_sample::sample_z`).
//!
//! Driver parameters come from one seeded `Xoshiro256pp` in a fixed order; the platoon is then
//! stepped with explicit-Euler kinematics. Trajectories are compared as raw bytes (`to_bits`),
//! so even a NaN pattern or a last-ulp change counts as a difference.

use vissim_w74::desired_distance::desired_distance;
use vissim_w74::rng::Xoshiro256pp;
use vissim_w74::step::{StepSource, step};
use vissim_w74::sumo_adapters::{SumoLeader, SumoVehicle, W74Driver, step_inputs};
use vissim_w74::z_sample::sample_z;

const VEHICLES: usize = 6;
const STEPS: usize = 300;
const DT: f64 = 0.1;
const LENGTH: f64 = 4.5;
const SPEED_LIMIT: f64 = 30.0;
// VISSIM W74 defaults: ax = 2, bx_add = 2, bx_mult = 3.
const AX: f64 = 2.0;
const BX_ADD: f64 = 2.0;
const BX_MULT: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Driver {
    z: f64,
    desired_speed: f64,
}

/// RNG stream order: per vehicle, `sample_z` (two uniforms) then one uniform for desired speed.
fn draw_drivers(rng: &mut Xoshiro256pp) -> Vec<Driver> {
    (0..VEHICLES)
        .map(|_| {
            let z = sample_z(rng);
            let desired_speed = 12.0 + 6.0 * rng.next_f64();
            Driver { z, desired_speed }
        })
        .collect()
}

fn source_byte(s: StepSource) -> u8 {
    match s {
        StepSource::Candidate => 0,
        StepSource::Acceleration => 1,
        StepSource::Builder2025 => 3,
        StepSource::Fallback => 2,
    }
}

/// Runs the platoon and returns its trajectory as bytes: per step, per vehicle
/// `pos`, `speed`, `accel` (little-endian f64 bits), then state code and source.
fn simulate(seed: u64) -> Vec<u8> {
    let mut rng = Xoshiro256pp::from_seed(seed);
    let drivers = draw_drivers(&mut rng);

    let mut pos: Vec<f64> = (0..VEHICLES).map(|i| 200.0 - 25.0 * i as f64).collect();
    let mut speed = vec![10.0; VEHICLES];
    let mut out = Vec::with_capacity(STEPS * VEHICLES * 26);

    for _ in 0..STEPS {
        // Accelerations from the start-of-step snapshot, so update order cannot leak in.
        let mut accel = vec![0.0; VEHICLES];
        let mut code = vec![0u8; VEHICLES];
        let mut source = vec![0u8; VEHICLES];
        for i in 0..VEHICLES {
            let d = drivers[i];
            let v = speed[i];
            if i == 0 {
                accel[i] = (d.desired_speed - v).clamp(-3.0, 2.0);
                continue;
            }
            let lead_speed = speed[i - 1];
            let gap = pos[i - 1] - pos[i] - LENGTH;
            let dv = v - lead_speed;
            let want = desired_distance(AX, BX_ADD, BX_MULT, d.z, v);
            let vehicle = SumoVehicle {
                pos: pos[i],
                decel: 4.0,
                emergency_decel: 9.0,
                accel: 2.5,
                lane_index: 0,
            };
            let leader = SumoLeader {
                pos: pos[i - 1],
                speed: lead_speed,
                vehicle_type: 1,
            };
            let driver = W74Driver {
                behavior_flag: false,
                vehicle_params: (0.5, 0.5),
                state: [gap, dv, want, v, d.z, gap, 0.0],
                value_callback: move |_: f64| lead_speed,
                callback_context: 0.0,
                direction_flag: 0,
                zs: d.z,
                recovery_flag: true,
            };
            let o = step(step_inputs(&vehicle, &leader, driver, SPEED_LIMIT), || {
                0.5 * (gap - want) - dv
            });
            accel[i] = o.acceleration;
            code[i] = o.state_code;
            source[i] = source_byte(o.source);
        }
        for i in 0..VEHICLES {
            speed[i] = (speed[i] + accel[i] * DT).max(0.0);
            pos[i] += speed[i] * DT;
            out.extend_from_slice(&pos[i].to_bits().to_le_bytes());
            out.extend_from_slice(&speed[i].to_bits().to_le_bytes());
            out.extend_from_slice(&accel[i].to_bits().to_le_bytes());
            out.push(code[i]);
            out.push(source[i]);
        }
    }
    out
}

#[test]
fn same_seed_gives_byte_identical_trajectories() {
    let a = simulate(42);
    let b = simulate(42);
    assert_eq!(a.len(), STEPS * VEHICLES * 26);
    assert!(a == b, "same seed and inputs produced different trajectories");
}

#[test]
fn different_seed_gives_different_trajectories() {
    let a = simulate(42);
    let b = simulate(43);
    assert_eq!(a.len(), b.len());
    assert_ne!(a, b);
    // The drivers themselves differ, so the change is not just downstream noise.
    let da = draw_drivers(&mut Xoshiro256pp::from_seed(42));
    let db = draw_drivers(&mut Xoshiro256pp::from_seed(43));
    assert_ne!(da, db);
}

#[test]
fn rng_stream_is_pinned() {
    // Golden values from the Python reference of the MathBase decompile (analysis/rng_mathbase.md).
    let mut r = Xoshiro256pp::from_seed(42);
    assert_eq!(r.next_u64(), 0xC757_960B_442B_0AC3);
    assert_eq!(r.next_u64(), 0x4BB2_2A7F_77FF_8C6C);
    assert_eq!(r.next_u64(), 0x0495_0439_D3C5_EAFE);
    assert_eq!(r.next_u64(), 0xB769_FB44_902F_2DC2);
    assert_eq!(
        Xoshiro256pp::from_seed(42).next_f64().to_bits(),
        0.7786802079682894_f64.to_bits()
    );
}

#[test]
fn rng_draw_order_is_stable() {
    // sample_z consumes exactly two uniforms when the first is nonzero.
    let mut a = Xoshiro256pp::from_seed(42);
    let mut b = a.clone();
    sample_z(&mut a);
    b.next_u64();
    b.next_u64();
    assert_eq!(a, b);

    // Drivers equal a by-hand replay of the documented order (z, then desired speed).
    let mut replay = Xoshiro256pp::from_seed(42);
    let expected: Vec<Driver> = (0..VEHICLES)
        .map(|_| {
            let z = sample_z(&mut replay);
            let desired_speed = 12.0 + 6.0 * replay.next_f64();
            Driver { z, desired_speed }
        })
        .collect();
    let mut rng = Xoshiro256pp::from_seed(42);
    assert_eq!(draw_drivers(&mut rng), expected);
    // Same number of draws consumed: both generators end in the same state.
    assert_eq!(rng, replay);

    // Swapping the draw order changes the drivers, so a reorder would be caught above.
    let mut swapped = Xoshiro256pp::from_seed(42);
    let first_speed = 12.0 + 6.0 * swapped.next_f64();
    let first_z = sample_z(&mut swapped);
    assert_ne!(
        Driver { z: first_z, desired_speed: first_speed },
        expected[0]
    );
}
