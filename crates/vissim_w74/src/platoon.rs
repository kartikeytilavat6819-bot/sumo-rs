//! Port of VISSIM 2027 Simulation.dll platoon-motion functions at
//! 0x180385db0 and 0x180386360 (decompiled, not original source).

/// Minimal vehicle state read by the recovered platoon calculators.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vehicle {
    pub front_coord: f64,
    pub route_coord: f64,
    pub speed: f64,
    pub min_acceleration: f64,
}

impl Default for Vehicle {
    fn default() -> Self {
        Self {
            front_coord: 0.0,
            route_coord: 0.0,
            speed: 0.0,
            min_acceleration: -9.0,
        }
    }
}

/// One record in a platoon part. Records have a 0x28-byte stride in the binary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatoonRecord<'a> {
    pub vehicle: &'a Vehicle,
    pub position: f64,
}

/// Translate `ComputeAccelerationOfPlatoonFollowerVehicle` at 0x180385db0.
pub fn compute_acceleration_of_platoon_follower_vehicle(
    current_speed: f64,
    target_speed: f64,
    time_to_reach: f64,
) -> f64 {
    (target_speed - current_speed) / time_to_reach
}

/// Translate
/// `CMotionCalculatorForLastVehicleOfPlatoonPartImpl::ComputeAccelerationOfLastVehicleTowardsDesiredGap`
/// at 0x180386360.
///
/// `records` must contain at least two entries. The final record is the vehicle
/// being calculated; the preceding record is its immediate leader.
pub fn compute_acceleration_of_last_vehicle_towards_desired_gap<'a>(
    records: &[PlatoonRecord<'a>],
    initial_free_distance: f64,
    a_nominal: f64,
    first_of_part: bool,
    dt: f64,
    free_distance_fn: &dyn Fn(&PlatoonRecord<'a>) -> f64,
) -> f64 {
    assert!(
        records.len() >= 2,
        "platoon part needs at least two records"
    );

    let last_index = records.len() - 1;
    let prior_index = last_index - 1;
    let last = &records[last_index];
    let prior = &records[prior_index];

    let predicted_pos = |vehicle: &Vehicle| vehicle.route_coord + 0.5 * dt * vehicle.speed;

    let rear_pos = if first_of_part && prior_index == 0 {
        prior.vehicle.route_coord
    } else {
        predicted_pos(prior.vehicle)
    };
    let gap = predicted_pos(last.vehicle) - rear_pos;

    if gap > 0.0 {
        let headway = free_distance_fn(last);
        let free_dist = last.position - prior.vehicle.front_coord - headway;

        if free_dist > 0.001 {
            // The binary computes (recordsEnd - recordsBegin) in bytes, shifts
            // by three, multiplies by 0.8, then subtracts one.
            let record_bytes = records.len() * 40;
            let gap_count = ((record_bytes >> 3) as f64) * 0.8 - 1.0;

            let mut brake = a_nominal - (gap * gap * gap_count) / (free_dist + free_dist);
            if brake < last.vehicle.min_acceleration {
                brake = last.vehicle.min_acceleration;
            }
            if brake <= -1.0 {
                return brake;
            }
        }
    }

    let mut free = initial_free_distance;
    for i in 1..last_index {
        let record = &records[i];
        let preceding = &records[i - 1];
        let rest =
            record.position - preceding.vehicle.front_coord - free_distance_fn(record) + free;
        free = if rest > 0.0 { rest } else { 0.0 };
    }

    let rest = last.position - prior.vehicle.front_coord - free_distance_fn(last) + free;
    let gap_to_desired = if rest > 0.0 { rest } else { 0.0 };

    let acceleration = (gap_to_desired / dt - last.vehicle.route_coord) / dt;
    acceleration.clamp(a_nominal - 2.0, a_nominal + 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platoon_follower_acceleration_matches_recovered_self_check() {
        assert_eq!(
            compute_acceleration_of_platoon_follower_vehicle(10.0, 30.0, 5.0),
            4.0
        );
    }

    #[test]
    fn last_vehicle_commits_to_the_recovered_hard_brake() {
        let v0 = Vehicle::default();
        let mut v1 = Vehicle::default();
        v1.route_coord = 90.0;
        v1.speed = 10.0;
        v1.front_coord = 150.0;
        let mut v2 = Vehicle::default();
        v2.route_coord = 100.0;
        v2.speed = 10.0;
        v2.min_acceleration = -10.0;

        let records = [
            PlatoonRecord {
                vehicle: &v0,
                position: 0.0,
            },
            PlatoonRecord {
                vehicle: &v1,
                position: 0.0,
            },
            PlatoonRecord {
                vehicle: &v2,
                position: 200.0,
            },
        ];

        let acceleration = compute_acceleration_of_last_vehicle_towards_desired_gap(
            &records,
            0.0,
            2.0,
            true,
            1.0,
            &|_| 0.0,
        );
        assert_eq!(acceleration, -9.0);
    }

    #[test]
    fn last_vehicle_accumulates_free_distance_and_clamps_acceleration() {
        let v0 = Vehicle::default();
        let mut v1 = Vehicle::default();
        v1.route_coord = 200.0;
        let mut v2 = Vehicle::default();
        v2.route_coord = 5.0;

        let records = [
            PlatoonRecord {
                vehicle: &v0,
                position: 0.0,
            },
            PlatoonRecord {
                vehicle: &v1,
                position: 10.0,
            },
            PlatoonRecord {
                vehicle: &v2,
                position: 20.0,
            },
        ];

        let mut calculate = |route_coord| {
            v2.route_coord = route_coord;
            let records = [
                PlatoonRecord {
                    vehicle: &v0,
                    position: 0.0,
                },
                PlatoonRecord {
                    vehicle: &v1,
                    position: 10.0,
                },
                PlatoonRecord {
                    vehicle: &v2,
                    position: 20.0,
                },
            ];
            compute_acceleration_of_last_vehicle_towards_desired_gap(
                &records,
                0.0,
                2.0,
                true,
                1.0,
                &|_| 0.0,
            )
        };

        assert_eq!(calculate(5.0), 4.0);
        assert_eq!(calculate(130.0), 0.0);
    }
}
