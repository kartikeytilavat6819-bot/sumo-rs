//! RBCController.dll (VISSIM 2027 ring-barrier controller) signal-group state transitions.
//!
//! Sources (RBCController.dll decompile, all names `FUN_*`, none recovered):
//! - `FUN_180087810`: VISSIM -> RBC signal-group state write (message tag `VonLSA`).
//! - `FUN_1800875d0`: RBC -> VISSIM signal-group state read.
//!
//! Only these two state tables are unambiguous in the decompile. The ring-barrier
//! phase timing loop (min green / extension / max-out / force-off / barrier crossing)
//! is not localized yet: its validators (`FUN_1800164b0`, `FUN_180017680`) exist,
//! but the runtime step that uses those values was not found. Not ported here.
//! Every state *name* is UNPROVEN; only the raw numbers are proven.

/// Error-table entry codes used by the two functions. The table holds two message
/// pointers per entry (+0x08 / +0x10, chosen by a language flag); texts UNPROVEN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RbcError {
    /// `FUN_180088cf0(2, "VonLSA", sg_id)`: no signal group with this id.
    UnknownSignalGroup(u32),
    /// Error table code 10: VISSIM state outside `0..=13` in the write path.
    InvalidVissimState(i32),
    /// Error table code 9: RBC state outside `0..=10` in the read path.
    InvalidRbcState(i32),
}

/// Signal-group record (stride 0x80 in the array at controller+0x1f4a8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RbcSignalGroup {
    /// +0x00: signal group id.
    pub id: u32,
    /// +0x2c: RBC-internal state code. UNPROVEN meaning of each value.
    pub state: u32,
    /// +0x34: byte written from the third argument. UNPROVEN meaning.
    pub flag: bool,
}

/// Write path of `FUN_180087810`: VISSIM state `vissim_state` for group `sg_id`.
///
/// shortcut: the static cache pointer `DAT_1800ce970` and the array fast path are not
/// modelled; lookup is by id, which gives the same group when ids are unique (the
/// std::map at +0x3e8c0 is the authoritative fallback). Upgrade if ids can repeat.
pub fn set_signal_group_state(
    groups: &mut [RbcSignalGroup],
    sg_id: u32,
    vissim_state: i32,
    flag: bool,
) -> Result<(), RbcError> {
    let g = groups
        .iter_mut()
        .find(|g| g.id == sg_id)
        .ok_or(RbcError::UnknownSignalGroup(sg_id))?;
    if vissim_state == 0 {
        // Returns before the flag byte is written.
        g.state = 5;
        return Ok(());
    }
    // Written before the range check, so it sticks even on error.
    g.flag = flag;
    g.state = match vissim_state {
        2 => 0,
        4 | 6 => 4,
        7 => 1,
        8 => 3,
        9 => 6,
        10 => 7,
        11 => 8,
        12 => 9,
        13 => 10,
        1 | 3 | 5 => 2,
        _ => return Err(RbcError::InvalidVissimState(vissim_state)),
    };
    Ok(())
}

/// `FUN_1800875d0`: RBC-internal state -> VISSIM state code.
/// Not the inverse of [`set_signal_group_state`] (e.g. 1 -> 2 here, but 7 -> 1 there).
pub fn to_vissim_state(rbc_state: i32) -> Result<i32, RbcError> {
    Ok(match rbc_state {
        0 => 4,
        1 | 4 => 2,
        2 => 0,
        3 => 1,
        5 => 3,
        6..=10 => rbc_state,
        _ => return Err(RbcError::InvalidRbcState(rbc_state)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn groups() -> Vec<RbcSignalGroup> {
        vec![
            RbcSignalGroup {
                id: 1,
                state: 0,
                flag: false,
            },
            RbcSignalGroup {
                id: 7,
                state: 0,
                flag: false,
            },
        ]
    }

    #[test]
    fn write_table_matches_decompile() {
        let expect = [
            (1, 2),
            (2, 0),
            (3, 2),
            (4, 4),
            (5, 2),
            (6, 4),
            (7, 1),
            (8, 3),
            (9, 6),
            (10, 7),
            (11, 8),
            (12, 9),
            (13, 10),
        ];
        for (ext, int) in expect {
            let mut g = groups();
            set_signal_group_state(&mut g, 7, ext, true).unwrap();
            assert_eq!((g[1].state, g[1].flag), (int, true), "ext {ext}");
            assert_eq!(g[0], groups()[0]);
        }
    }

    #[test]
    fn write_zero_skips_flag_and_errors_keep_flag() {
        let mut g = groups();
        set_signal_group_state(&mut g, 1, 0, true).unwrap();
        assert_eq!((g[0].state, g[0].flag), (5, false));

        assert_eq!(
            set_signal_group_state(&mut g, 1, 14, true),
            Err(RbcError::InvalidVissimState(14))
        );
        assert_eq!((g[0].state, g[0].flag), (5, true));
        assert_eq!(
            set_signal_group_state(&mut g, 1, -1, false),
            Err(RbcError::InvalidVissimState(-1))
        );
        assert_eq!(
            set_signal_group_state(&mut g, 3, 2, false),
            Err(RbcError::UnknownSignalGroup(3))
        );
    }

    #[test]
    fn read_table_matches_decompile() {
        let expect = [
            (0, 4),
            (1, 2),
            (2, 0),
            (3, 1),
            (4, 2),
            (5, 3),
            (6, 6),
            (7, 7),
            (8, 8),
            (9, 9),
            (10, 10),
        ];
        for (int, ext) in expect {
            assert_eq!(to_vissim_state(int), Ok(ext));
        }
        assert_eq!(to_vissim_state(11), Err(RbcError::InvalidRbcState(11)));
        assert_eq!(to_vissim_state(-1), Err(RbcError::InvalidRbcState(-1)));
    }
}
