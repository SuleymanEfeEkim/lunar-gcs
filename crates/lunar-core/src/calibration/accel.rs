//! 6-position accelerometer calibration state machine (SPEC 2.8).

use crate::calibration::types::{
    ACCEL_POS_FAILED, ACCEL_POS_SUCCESS, CalibrationError, CalibrationEvent, accel_pos_name,
    accel_pos_name_tr,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccelCalState {
    Idle,
    WaitingForPos { current_pos: Option<u32> },
    PosAcknowledged { pos: u32 },
    Completed { success: bool, message: String },
}

pub struct AccelCalEngine {
    state: AccelCalState,
}

impl Default for AccelCalEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AccelCalEngine {
    pub fn new() -> Self {
        Self {
            state: AccelCalState::Idle,
        }
    }

    pub fn state(&self) -> &AccelCalState {
        &self.state
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.state,
            AccelCalState::WaitingForPos { .. } | AccelCalState::PosAcknowledged { .. }
        )
    }

    pub fn start(&mut self) -> Result<(), CalibrationError> {
        self.state = AccelCalState::WaitingForPos { current_pos: None };
        Ok(())
    }

    pub fn cancel(&mut self) {
        self.state = AccelCalState::Idle;
    }

    pub fn on_vehicle_pos_cmd(&mut self, pos_val: u32) -> Option<CalibrationEvent> {
        if !self.is_active() && pos_val != ACCEL_POS_SUCCESS && pos_val != ACCEL_POS_FAILED {
            // If vehicle sends a position command, consider it started
            self.state = AccelCalState::WaitingForPos {
                current_pos: Some(pos_val),
            };
        }

        if pos_val == ACCEL_POS_SUCCESS {
            let msg = crate::lang::pick(
                "İvmeölçer kalibrasyonu başarıyla tamamlandı",
                "Accelerometer calibration completed successfully",
            )
            .to_string();
            self.state = AccelCalState::Completed {
                success: true,
                message: msg.clone(),
            };
            return Some(CalibrationEvent::AccelComplete {
                success: true,
                message: msg,
            });
        }

        if pos_val == ACCEL_POS_FAILED {
            let msg = crate::lang::pick(
                "İvmeölçer kalibrasyonu başarısız oldu",
                "Accelerometer calibration failed",
            )
            .to_string();
            self.state = AccelCalState::Completed {
                success: false,
                message: msg.clone(),
            };
            return Some(CalibrationEvent::AccelComplete {
                success: false,
                message: msg,
            });
        }

        self.state = AccelCalState::WaitingForPos {
            current_pos: Some(pos_val),
        };
        Some(CalibrationEvent::AccelPosRequested {
            pos: pos_val,
            pos_name: accel_pos_name(pos_val).to_string(),
            pos_name_tr: accel_pos_name_tr(pos_val).to_string(),
        })
    }

    pub fn on_statustext(&mut self, text: &str) -> Option<CalibrationEvent> {
        if !self.is_active() {
            return None;
        }
        let lower = text.to_ascii_lowercase();
        if lower.contains("calibration successful") || lower.contains("accelcal successful") {
            self.state = AccelCalState::Completed {
                success: true,
                message: text.to_string(),
            };
            Some(CalibrationEvent::AccelComplete {
                success: true,
                message: text.to_string(),
            })
        } else if lower.contains("calibration failed") || lower.contains("accelcal failed") {
            self.state = AccelCalState::Completed {
                success: false,
                message: text.to_string(),
            };
            Some(CalibrationEvent::AccelComplete {
                success: false,
                message: text.to_string(),
            })
        } else {
            None
        }
    }

    pub fn acknowledge_pos(&mut self, pos: u32) -> Result<(), CalibrationError> {
        if !self.is_active() {
            return Err(CalibrationError::InvalidState(
                crate::lang::pick(
                    "İvmeölçer kalibrasyonu aktif değil",
                    "Accelerometer calibration is not active",
                )
                .to_string(),
            ));
        }
        self.state = AccelCalState::PosAcknowledged { pos };
        Ok(())
    }
}
