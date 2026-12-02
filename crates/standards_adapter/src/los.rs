//! Delay-quality (level-of-service) bands for the report.
//!
//! LOS letters are reported only where a published delay threshold exists for
//! the scenario's control type. Today that is the signalized-intersection
//! table; stop-controlled and roundabout thresholds depend on a control type
//! (two-way vs all-way stop, roundabout) the scenario does not carry, so those
//! cases get no bands and a stated reason instead of a guessed letter.
//!
//! The evaluator ships the thresholds; the browser applies them to the delay it
//! measured from the recorded run, so the letter always cites this table.

use serde::{Deserialize, Serialize};

use crate::wire::SourceWire;

/// One LOS band: delays above the previous band's bound and up to `max_delay_s`
/// (inclusive). `None` is the open-ended last band.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LosBandWire {
    pub band: String,
    pub max_delay_s: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelayQualityWire {
    /// `signalized` or `unsignalized`.
    pub control: String,
    /// What delay the bands are applied to.
    pub measure: String,
    /// Empty when no published threshold applies to this control type.
    pub bands: Vec<LosBandWire>,
    /// Why there are no bands, when `bands` is empty.
    pub reason: Option<String>,
    /// Limits of the delay-quality reading; shown next to every letter.
    pub caveat: String,
    pub section: String,
    pub source: SourceWire,
}

/// Signalized-intersection control-delay thresholds (s/veh), upper bound per band.
const SIGNALIZED_BANDS: [(&str, Option<f64>); 6] = [
    ("A", Some(10.0)),
    ("B", Some(20.0)),
    ("C", Some(35.0)),
    ("D", Some(55.0)),
    ("E", Some(80.0)),
    ("F", None),
];

pub fn delay_quality(signalized: bool) -> DelayQualityWire {
    let (bands, reason) = if signalized {
        let bands = SIGNALIZED_BANDS
            .iter()
            .map(|(band, max_delay_s)| LosBandWire {
                band: (*band).to_owned(),
                max_delay_s: *max_delay_s,
            })
            .collect();
        (bands, None)
    } else {
        (
            Vec::new(),
            Some(
                "No signal plan: unsignalized LOS thresholds depend on the stop or roundabout \
                 control type, which the scenario does not record."
                    .to_owned(),
            ),
        )
    };
    DelayQualityWire {
        control: if signalized { "signalized" } else { "unsignalized" }.to_owned(),
        measure: "Mean simulated time loss per vehicle (SUMO timeLoss), used in place of \
                  HCM control delay"
            .to_owned(),
        bands,
        reason,
        caveat: "Delay-quality band from simulated delay only; the volume-to-capacity \
                 criterion is not checked. Not an HCM capacity analysis and not a \
                 compliance determination."
            .to_owned(),
        section: "Chapter 7, 7.1.2 Motor Vehicle Delay and Level of Service".to_owned(),
        source: SourceWire {
            id: "fhwa-hrt-04-091".to_owned(),
            publisher: "Federal Highway Administration".to_owned(),
            title: "Signalized Intersections: Informational Guide (FHWA-HRT-04-091)".to_owned(),
            edition: "August 2004".to_owned(),
            revision: Some("Table 33, restating HCM 2000 thresholds".to_owned()),
            effective_on: None,
            url: "https://www.fhwa.dot.gov/publications/research/safety/04091/07.cfm".to_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signalized_bands_follow_fhwa_table_33() {
        let model = delay_quality(true);
        let bounds: Vec<(&str, Option<f64>)> = model
            .bands
            .iter()
            .map(|band| (band.band.as_str(), band.max_delay_s))
            .collect();
        assert_eq!(
            bounds,
            [
                ("A", Some(10.0)),
                ("B", Some(20.0)),
                ("C", Some(35.0)),
                ("D", Some(55.0)),
                ("E", Some(80.0)),
                ("F", None),
            ]
        );
        assert!(model.reason.is_none());
        assert!(model.source.url.starts_with("https://www.fhwa.dot.gov/"));
    }

    #[test]
    fn unsignalized_gets_no_letter_and_a_reason() {
        let model = delay_quality(false);
        assert!(model.bands.is_empty());
        assert!(model.reason.unwrap().contains("control type"));
    }
}
