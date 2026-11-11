//! RC channel tracker and calibration recorder (SPEC 2.8).

use crate::calibration::types::{CalibrationError, CalibrationEvent, RcMinMaxTrim};

pub struct RcCalEngine {
    is_calibrating: bool,
    current: Vec<u16>,
    min: Vec<u16>,
    max: Vec<u16>,
    trim: Vec<u16>,
    last_rssi: u8,
}

impl Default for RcCalEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RcCalEngine {
    pub fn new() -> Self {
        Self {
            is_calibrating: false,
            current: vec![1500; 16],
            min: vec![1500; 16],
            max: vec![1500; 16],
            trim: vec![1500; 16],
            last_rssi: 0,
        }
    }

    pub fn is_calibrating(&self) -> bool {
        self.is_calibrating
    }

    pub fn start(&mut self) -> Result<(), CalibrationError> {
        self.is_calibrating = true;
        // Seed min/max with current values
        self.min = self.current.clone();
        self.max = self.current.clone();
        Ok(())
    }

    pub fn on_channels(
        &mut self,
        raw: &[u16],
        rssi: u8,
    ) -> (CalibrationEvent, Option<CalibrationEvent>) {
        self.last_rssi = rssi;
        let count = raw.len().min(16);

        if self.current.len() < count {
            self.current.resize(count, 1500);
            self.min.resize(count, 1500);
            self.max.resize(count, 1500);
            self.trim.resize(count, 1500);
        }

        for (i, &val) in raw.iter().take(count).enumerate() {
            if val > 0 {
                self.current[i] = val;
                if self.is_calibrating {
                    if self.min[i] == 0 || val < self.min[i] {
                        self.min[i] = val;
                    }
                    if val > self.max[i] {
                        self.max[i] = val;
                    }
                }
            }
        }

        let raw_ev = CalibrationEvent::RcChannelsRaw {
            channels: self.current.clone(),
            rssi,
        };

        let cal_ev = if self.is_calibrating {
            Some(CalibrationEvent::RcCalProgress {
                min: self.min.clone(),
                max: self.max.clone(),
                trim: self.trim.clone(),
            })
        } else {
            None
        };

        (raw_ev, cal_ev)
    }

    pub fn save_trim(&mut self) -> RcMinMaxTrim {
        self.trim = self.current.clone();
        RcMinMaxTrim {
            min: self.min.clone(),
            max: self.max.clone(),
            trim: self.trim.clone(),
        }
    }

    pub fn stop(&mut self) -> RcMinMaxTrim {
        self.is_calibrating = false;
        RcMinMaxTrim {
            min: self.min.clone(),
            max: self.max.clone(),
            trim: self.trim.clone(),
        }
    }

    pub fn get_summary(&self) -> RcMinMaxTrim {
        RcMinMaxTrim {
            min: self.min.clone(),
            max: self.max.clone(),
            trim: self.trim.clone(),
        }
    }
}
