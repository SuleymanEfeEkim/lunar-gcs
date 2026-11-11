//! Onboard compass calibration state machine (SPEC 2.8).

use crate::calibration::types::{
    CalibrationError, CalibrationEvent, MAG_CAL_FAILED, MAG_CAL_SUCCESS,
};

#[derive(Debug, Clone, PartialEq)]
pub struct CompassReportItem {
    pub compass_id: u8,
    pub cal_status: u8,
    pub fitness: f32,
    pub autosaved: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CompassCalState {
    Idle,
    Running,
    WaitingAccept { reports: Vec<CompassReportItem> },
    Completed { success: bool },
}

pub struct CompassCalEngine {
    state: CompassCalState,
}

impl Default for CompassCalEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CompassCalEngine {
    pub fn new() -> Self {
        Self {
            state: CompassCalState::Idle,
        }
    }

    pub fn state(&self) -> &CompassCalState {
        &self.state
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.state,
            CompassCalState::Running | CompassCalState::WaitingAccept { .. }
        )
    }

    pub fn start(&mut self) -> Result<(), CalibrationError> {
        self.state = CompassCalState::Running;
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.state = CompassCalState::Idle;
    }

    pub fn on_progress(
        &mut self,
        compass_id: u8,
        completion_pct: u8,
        cal_status: u8,
    ) -> Option<CalibrationEvent> {
        if self.state == CompassCalState::Idle {
            self.state = CompassCalState::Running;
        }

        Some(CalibrationEvent::CompassProgress {
            compass_id,
            pct: completion_pct,
            status: cal_status,
        })
    }

    pub fn on_report(
        &mut self,
        compass_id: u8,
        cal_status: u8,
        fitness: f32,
        autosaved: bool,
    ) -> (Option<CalibrationEvent>, Option<CalibrationEvent>) {
        if self.state == CompassCalState::Idle {
            self.state = CompassCalState::Running;
        }

        let report_ev = CalibrationEvent::CompassReport {
            compass_id,
            fitness,
            status: cal_status,
            autosaved,
        };

        let complete_ev = if cal_status == MAG_CAL_SUCCESS {
            if autosaved {
                self.state = CompassCalState::Completed { success: true };
                Some(CalibrationEvent::CompassComplete {
                    success: true,
                    reboot_required: true,
                })
            } else {
                match &mut self.state {
                    CompassCalState::WaitingAccept { reports } => {
                        reports.push(CompassReportItem {
                            compass_id,
                            cal_status,
                            fitness,
                            autosaved,
                        });
                    }
                    _ => {
                        self.state = CompassCalState::WaitingAccept {
                            reports: vec![CompassReportItem {
                                compass_id,
                                cal_status,
                                fitness,
                                autosaved,
                            }],
                        };
                    }
                }
                None
            }
        } else if cal_status == MAG_CAL_FAILED {
            self.state = CompassCalState::Completed { success: false };
            Some(CalibrationEvent::CompassComplete {
                success: false,
                reboot_required: false,
            })
        } else {
            None
        };

        (Some(report_ev), complete_ev)
    }

    pub fn accept(&mut self) -> Result<Option<CalibrationEvent>, CalibrationError> {
        self.state = CompassCalState::Completed { success: true };
        Ok(Some(CalibrationEvent::CompassComplete {
            success: true,
            reboot_required: true,
        }))
    }
}
