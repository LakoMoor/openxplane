//! X-Plane 10 Air Traffic Control (ATC) state machine & taxi-route clearance generator.

use xpl_formats::TaxiRoute;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtcPhase {
    Idle,
    ClearanceDelivery,
    GroundTaxiOut,
    TowerHoldShort,
    TowerClearedTakeoff,
    Departure,
    ApproachVectors,
    TowerClearedLand,
    GroundTaxiIn,
}

impl AtcPhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle (File Flight Plan)",
            Self::ClearanceDelivery => "Clearance Delivery",
            Self::GroundTaxiOut => "Ground (Taxi to Runway)",
            Self::TowerHoldShort => "Tower (Hold Short)",
            Self::TowerClearedTakeoff => "Tower (Cleared for Takeoff)",
            Self::Departure => "Departure / Center",
            Self::ApproachVectors => "Approach (Vectors for ILS)",
            Self::TowerClearedLand => "Tower (Cleared to Land)",
            Self::GroundTaxiIn => "Ground (Taxi to Gate)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AtcController {
    pub phase: AtcPhase,
    pub airport_icao: String,
    pub active_runway: String,
    pub callsign: String,
    pub qnh_inhg: f32,
    pub squawk: u16,
    pub assigned_alt_ft: f32,
    pub active_taxi_route: Option<TaxiRoute>,
    pub log: Vec<String>,
}

impl Default for AtcController {
    fn default() -> Self {
        Self::new("KSEA", "16L", "N172SP")
    }
}

impl AtcController {
    pub fn new(icao: &str, runway: &str, callsign: &str) -> Self {
        Self {
            phase: AtcPhase::Idle,
            airport_icao: icao.to_string(),
            active_runway: runway.to_string(),
            callsign: callsign.to_string(),
            qnh_inhg: 29.92,
            squawk: 4521,
            assigned_alt_ft: 5000.0,
            active_taxi_route: None,
            log: vec![format!(
                "{icao} ATIS: Runway {runway} in use, Altimeter 29.92."
            )],
        }
    }

    fn push_msg(&mut self, msg: String) {
        self.log.push(msg);
        if self.log.len() > 24 {
            self.log.remove(0);
        }
    }

    pub fn request_clearance(&mut self) {
        self.phase = AtcPhase::ClearanceDelivery;
        self.push_msg(format!(
            "{} Delivery: {}, cleared IFR as filed, climb and maintain {:.0} ft, squawk {:04}, expect Runway {}.",
            self.airport_icao, self.callsign, self.assigned_alt_ft, self.squawk, self.active_runway
        ));
    }

    pub fn request_taxi_out(&mut self, route: Option<TaxiRoute>) {
        self.phase = AtcPhase::GroundTaxiOut;
        let via = route
            .as_ref()
            .filter(|r| !r.taxiway_names.is_empty())
            .map(|r| r.taxiway_names.join(", "))
            .unwrap_or_else(|| "Alpha, Bravo".to_string());
        self.active_taxi_route = route;
        self.push_msg(format!(
            "{} Ground: {}, taxi to Runway {} via {}, altimeter {:.2}.",
            self.airport_icao, self.callsign, self.active_runway, via, self.qnh_inhg
        ));
    }

    pub fn request_takeoff(&mut self) {
        self.phase = AtcPhase::TowerClearedTakeoff;
        self.active_taxi_route = None;
        self.push_msg(format!(
            "{} Tower: {}, wind calm, Runway {} cleared for takeoff.",
            self.airport_icao, self.callsign, self.active_runway
        ));
    }

    pub fn contact_departure(&mut self) {
        self.phase = AtcPhase::Departure;
        self.push_msg(format!(
            "{} Departure: {}, radar contact, climb and maintain FL180.",
            self.airport_icao, self.callsign
        ));
    }

    pub fn request_ils_approach(&mut self) {
        self.phase = AtcPhase::ApproachVectors;
        self.push_msg(format!(
            "{} Approach: {}, descend and maintain 3000 ft, vectors ILS Runway {} approach.",
            self.airport_icao, self.callsign, self.active_runway
        ));
    }

    pub fn request_landing(&mut self) {
        self.phase = AtcPhase::TowerClearedLand;
        self.push_msg(format!(
            "{} Tower: {}, Runway {} cleared to land, altimeter {:.2}.",
            self.airport_icao, self.callsign, self.active_runway, self.qnh_inhg
        ));
    }

    pub fn request_taxi_in(&mut self, route: Option<TaxiRoute>) {
        self.phase = AtcPhase::GroundTaxiIn;
        let via = route
            .as_ref()
            .filter(|r| !r.taxiway_names.is_empty())
            .map(|r| r.taxiway_names.join(", "))
            .unwrap_or_else(|| "Bravo, Ramp".to_string());
        self.active_taxi_route = route;
        self.push_msg(format!(
            "{} Ground: {}, taxi to the gate via {}.",
            self.airport_icao, self.callsign, via
        ));
    }

    pub fn last_message(&self) -> &str {
        self.log.last().map(String::as_str).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atc_state_machine_full_flight_lifecycle() {
        let mut atc = AtcController::new("KSEA", "16L", "UAL412");
        assert_eq!(atc.phase, AtcPhase::Idle);

        atc.request_clearance();
        assert_eq!(atc.phase, AtcPhase::ClearanceDelivery);
        assert!(atc.last_message().contains("cleared IFR"));

        let route = TaxiRoute {
            node_ids: vec![1, 2, 3],
            waypoints: vec![(47.44, -122.30), (47.45, -122.30), (47.46, -122.31)],
            taxiway_names: vec!["A".to_string(), "B".to_string(), "Q".to_string()],
            total_dist_m: 850.0,
        };
        atc.request_taxi_out(Some(route));
        assert_eq!(atc.phase, AtcPhase::GroundTaxiOut);
        assert!(atc.last_message().contains("via A, B, Q"));

        atc.request_takeoff();
        assert_eq!(atc.phase, AtcPhase::TowerClearedTakeoff);
        assert!(atc.last_message().contains("cleared for takeoff"));

        atc.contact_departure();
        assert_eq!(atc.phase, AtcPhase::Departure);

        atc.request_ils_approach();
        assert_eq!(atc.phase, AtcPhase::ApproachVectors);

        atc.request_landing();
        assert_eq!(atc.phase, AtcPhase::TowerClearedLand);
        assert!(atc.last_message().contains("cleared to land"));

        atc.request_taxi_in(None);
        assert_eq!(atc.phase, AtcPhase::GroundTaxiIn);
    }
}
