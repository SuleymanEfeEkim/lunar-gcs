//! Calibration subsystem for ArduPilot vehicles (SPEC 2.8).
//!
//! Handles 6-position accelerometer calibration, onboard compass calibration,
//! gyro, level, baro, RC channel streaming and recording, and motor testing.

pub mod accel;
pub mod compass;
pub mod rc;
pub mod types;

#[cfg(test)]
mod tests;

pub use accel::{AccelCalEngine, AccelCalState};
pub use compass::{CompassCalEngine, CompassCalState, CompassReportItem};
pub use rc::RcCalEngine;
pub use types::*;

use mavlink::dialects::ardupilotmega::{
    COMMAND_LONG_DATA, COMPASSMOT_STATUS_DATA, MAG_CAL_PROGRESS_DATA, MAG_CAL_REPORT_DATA, MavCmd,
    MavMessage, MavResult, RC_CHANNELS_DATA, STATUSTEXT_DATA,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::command::{CommandClient, LiveVehicleState};
use crate::connection::VehicleIdentity;
use crate::link::{LinkError, LinkSender};

pub(crate) enum CalibrationTaskMsg {
    StartAccelCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    SendAccelPos {
        pos: u32,
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    CancelAccelCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    StartCompassCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    AcceptCompassCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    CancelCompassCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    FinishCompassMot {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    SetRcStream {
        enable: bool,
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    StartRcCal {
        reply: oneshot::Sender<Result<(), CalibrationError>>,
    },
    SaveRcTrim {
        reply: oneshot::Sender<Result<RcMinMaxTrim, CalibrationError>>,
    },
    StopRcCal {
        reply: oneshot::Sender<Result<RcMinMaxTrim, CalibrationError>>,
    },
    GetRcSummary {
        reply: oneshot::Sender<RcMinMaxTrim>,
    },
}

/// Client handle for triggering calibration operations.
#[derive(Clone, Debug)]
pub struct CalibrationClient {
    tx: mpsc::Sender<CalibrationTaskMsg>,
    event_tx: broadcast::Sender<CalibrationEvent>,
    commands: CommandClient,
    #[allow(dead_code)] // kept for upcoming calibration preconditions
    live_state: watch::Receiver<LiveVehicleState>,
}

impl CalibrationClient {
    pub(crate) fn new(
        tx: mpsc::Sender<CalibrationTaskMsg>,
        event_tx: broadcast::Sender<CalibrationEvent>,
        commands: CommandClient,
        #[allow(dead_code)] // kept for upcoming calibration preconditions
        live_state: watch::Receiver<LiveVehicleState>,
    ) -> Self {
        Self {
            tx,
            event_tx,
            commands,
            live_state,
        }
    }

    /// Subscribe to live calibration events (accel prompt, compass progress, RC stream, etc.).
    pub fn subscribe(&self) -> broadcast::Receiver<CalibrationEvent> {
        self.event_tx.subscribe()
    }

    pub fn commands(&self) -> &CommandClient {
        &self.commands
    }

    pub async fn calibrate_gyro(&self) -> Result<(), CalibrationError> {
        self.commands.calibrate_gyro().await?;
        let _ = self.event_tx.send(CalibrationEvent::SimpleCalComplete {
            kind: "gyro".to_string(),
            success: true,
            message: crate::lang::pick(
                "Gyro kalibrasyonu başarıyla tamamlandı",
                "Gyroscope calibration completed successfully",
            )
            .to_string(),
        });
        Ok(())
    }

    pub async fn calibrate_level(&self) -> Result<(), CalibrationError> {
        self.commands.calibrate_level().await?;
        let _ = self.event_tx.send(CalibrationEvent::SimpleCalComplete {
            kind: "level".to_string(),
            success: true,
            message: crate::lang::pick(
                "Level kalibrasyonu başarıyla tamamlandı",
                "Level calibration completed successfully",
            )
            .to_string(),
        });
        Ok(())
    }

    pub async fn calibrate_baro(&self) -> Result<(), CalibrationError> {
        self.commands.calibrate_baro().await?;
        let _ = self.event_tx.send(CalibrationEvent::SimpleCalComplete {
            kind: "baro".to_string(),
            success: true,
            message: crate::lang::pick(
                "Barometre kalibrasyonu başarıyla tamamlandı",
                "Barometer calibration completed successfully",
            )
            .to_string(),
        });
        Ok(())
    }

    pub async fn start_accel_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::StartAccelCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))??;
        self.commands.start_accel_cal().await?;
        Ok(())
    }

    pub async fn send_accel_pos(&self, pos: u32) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::SendAccelPos {
                pos,
                reply: reply_tx,
            })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn cancel_accel_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::CancelAccelCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn start_compass_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::StartCompassCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))??;
        self.commands.start_mag_cal().await?;
        Ok(())
    }

    pub async fn accept_compass_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::AcceptCompassCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))??;
        self.commands.accept_mag_cal().await?;
        Ok(())
    }

    pub async fn cancel_compass_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::CancelCompassCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))??;
        self.commands.cancel_mag_cal().await?;
        Ok(())
    }

    /// Finish a running CompassMot: ArduCopter's CompassMot loop runs until the GCS sends a
    /// `COMMAND_ACK` (Mission Planner's "Finish"); only then does it stop the motors, save
    /// `COMPASS_MOT_*` and disarm. Lowering the throttle alone does not end it.
    /// (ArduCopter `compassmot.cpp`: `while (command_ack_start == command_ack_counter && ...)`.)
    pub async fn finish_compassmot(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::FinishCompassMot { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    /// Start CompassMot (compass-motor interference calibration) via
    /// `MAV_CMD_PREFLIGHT_CALIBRATION` with `param6 = 1` (all other params 0).
    pub async fn start_compassmot(&self) -> Result<MavResult, CalibrationError> {
        if self.live_state.borrow().identity.is_none() {
            return Err(CalibrationError::NoVehicle);
        }
        if self.commands.is_armed_or_arming() {
            return Err(CalibrationError::PreconditionFailed(
                "compassmot refused while armed".to_string(),
            ));
        }
        let result = self
            .commands
            .command_long(
                MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
                [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                crate::command::CmdOpts::default(),
            )
            .await?;
        Ok(result)
    }

    pub async fn set_rc_stream(&self, enable: bool) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::SetRcStream {
                enable,
                reply: reply_tx,
            })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn start_rc_cal(&self) -> Result<(), CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::StartRcCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn save_rc_trim(&self) -> Result<RcMinMaxTrim, CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::SaveRcTrim { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn stop_rc_cal(&self) -> Result<RcMinMaxTrim, CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::StopRcCal { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?
    }

    pub async fn get_rc_summary(&self) -> Result<RcMinMaxTrim, CalibrationError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(CalibrationTaskMsg::GetRcSummary { reply: reply_tx })
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))?;
        reply_rx
            .await
            .map_err(|_| CalibrationError::Link(LinkError::Closed))
    }

    pub async fn motor_test(
        &self,
        motor: u8,
        throttle_pct: f32,
        duration_s: f32,
    ) -> Result<(), CalibrationError> {
        if self.commands.is_armed_or_arming() {
            return Err(CalibrationError::PreconditionFailed(
                "motor test refused while armed".to_string(),
            ));
        }
        self.commands
            .motor_test(motor, throttle_pct, duration_s)
            .await?;
        let _ = self.event_tx.send(CalibrationEvent::MotorTestComplete {
            motor,
            success: true,
            message: if crate::lang::is_english() {
                format!("Motor {motor} test completed")
            } else {
                format!("Motor {motor} testi tamamlandı")
            },
        });
        Ok(())
    }
}

/// The calibration engine running inside the connection task.
pub struct CalibrationEngine {
    pub accel: AccelCalEngine,
    pub compass: CompassCalEngine,
    pub rc: RcCalEngine,
    event_tx: broadcast::Sender<CalibrationEvent>,
}

impl CalibrationEngine {
    pub fn new(event_tx: broadcast::Sender<CalibrationEvent>) -> Self {
        Self {
            accel: AccelCalEngine::new(),
            compass: CompassCalEngine::new(),
            rc: RcCalEngine::new(),
            event_tx,
        }
    }

    /// Resets per-vehicle calibration state when switching vehicles.
    pub fn reset(&mut self) {
        self.accel = AccelCalEngine::new();
        self.compass = CompassCalEngine::new();
        self.rc = RcCalEngine::new();
    }

    pub(crate) async fn handle_task_msg(
        &mut self,
        msg: CalibrationTaskMsg,
        sender: &LinkSender,
        target: Option<&VehicleIdentity>,
    ) {
        match msg {
            CalibrationTaskMsg::StartAccelCal { reply } => {
                if target.is_none() {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                }
                let res = self.accel.start();
                let _ = reply.send(res);
            }
            CalibrationTaskMsg::SendAccelPos { pos, reply } => {
                let Some(tgt) = target else {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                };
                if let Err(e) = self.accel.acknowledge_pos(pos) {
                    let _ = reply.send(Err(e));
                    return;
                }
                let msg = accelcal_vehicle_pos_msg(tgt, pos);
                if let Err(e) = sender.send(&msg).await {
                    let _ = reply.send(Err(CalibrationError::Link(e)));
                    return;
                }
                let _ = reply.send(Ok(()));
            }
            CalibrationTaskMsg::CancelAccelCal { reply } => {
                self.accel.cancel();
                let _ = reply.send(Ok(()));
            }
            CalibrationTaskMsg::StartCompassCal { reply } => {
                if target.is_none() {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                }
                let res = self.compass.start();
                let _ = reply.send(res);
            }
            CalibrationTaskMsg::AcceptCompassCal { reply } => {
                if target.is_none() {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                }
                let complete_ev = match self.compass.accept() {
                    Ok(ev) => ev,
                    Err(e) => {
                        let _ = reply.send(Err(e));
                        return;
                    }
                };
                if let Some(ev) = complete_ev {
                    let _ = self.event_tx.send(ev);
                }
                let _ = reply.send(Ok(()));
            }
            CalibrationTaskMsg::CancelCompassCal { reply } => {
                if target.is_none() {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                }
                self.compass.cancel();
                let _ = reply.send(Ok(()));
            }
            CalibrationTaskMsg::FinishCompassMot { reply } => {
                let Some(tgt) = target else {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                };
                let msg = compassmot_finish_msg(tgt);
                let res = sender.send(&msg).await.map_err(CalibrationError::Link);
                let _ = reply.send(res);
            }
            CalibrationTaskMsg::SetRcStream { enable, reply } => {
                let Some(tgt) = target else {
                    let _ = reply.send(Err(CalibrationError::NoVehicle));
                    return;
                };
                let hz = if enable { 20.0 } else { 5.0 };
                let msg = crate::connection::set_message_interval(tgt, 65, hz);
                if let Err(e) = sender.send(&msg).await {
                    let _ = reply.send(Err(CalibrationError::Link(e)));
                    return;
                }
                let _ = reply.send(Ok(()));
            }
            CalibrationTaskMsg::StartRcCal { reply } => {
                let res = self.rc.start();
                let _ = reply.send(res);
            }
            CalibrationTaskMsg::SaveRcTrim { reply } => {
                let trim = self.rc.save_trim();
                let _ = self.event_tx.send(CalibrationEvent::RcCalProgress {
                    min: trim.min.clone(),
                    max: trim.max.clone(),
                    trim: trim.trim.clone(),
                });
                let _ = reply.send(Ok(trim));
            }
            CalibrationTaskMsg::StopRcCal { reply } => {
                let res = self.rc.stop();
                let _ = reply.send(Ok(res));
            }
            CalibrationTaskMsg::GetRcSummary { reply } => {
                let _ = reply.send(self.rc.get_summary());
            }
        }
    }

    pub fn on_accelcal_pos_from_vehicle(&mut self, cmd: &COMMAND_LONG_DATA) {
        let pos = cmd.param1.round() as u32;
        if let Some(ev) = self.accel.on_vehicle_pos_cmd(pos) {
            let _ = self.event_tx.send(ev);
        }
    }

    pub fn on_statustext(&mut self, st: &STATUSTEXT_DATA) {
        let text: String = st
            .text
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| char::from(b))
            .collect();
        if let Some(ev) = self.accel.on_statustext(&text) {
            let _ = self.event_tx.send(ev);
        }
    }

    pub fn on_mag_cal_progress(&mut self, p: &MAG_CAL_PROGRESS_DATA) {
        if let Some(ev) =
            self.compass
                .on_progress(p.compass_id, p.completion_pct, p.cal_status as u8)
        {
            let _ = self.event_tx.send(ev);
        }
    }

    pub fn on_mag_cal_report(&mut self, r: &MAG_CAL_REPORT_DATA) {
        let (report_ev, complete_ev) = self.compass.on_report(
            r.compass_id,
            r.cal_status as u8,
            r.fitness,
            r.autosaved != 0,
        );
        if let Some(ev) = report_ev {
            let _ = self.event_tx.send(ev);
        }
        if let Some(ev) = complete_ev {
            let _ = self.event_tx.send(ev);
        }
    }

    pub fn on_compassmot_status(&mut self, s: &COMPASSMOT_STATUS_DATA) {
        // MAVLink COMPASSMOT_STATUS.throttle is in decipercent (0..1000 -> 0.0..100.0 %).
        let ev = CalibrationEvent::CompassMotStatus {
            throttle_pct: f32::from(s.throttle) / 10.0,
            current_a: s.current,
            interference_pct: s.interference,
            comp_x: s.CompensationX,
            comp_y: s.CompensationY,
            comp_z: s.CompensationZ,
        };
        let _ = self.event_tx.send(ev);
    }

    pub fn on_rc_channels(&mut self, rc: &RC_CHANNELS_DATA) {
        let raw = [
            rc.chan1_raw,
            rc.chan2_raw,
            rc.chan3_raw,
            rc.chan4_raw,
            rc.chan5_raw,
            rc.chan6_raw,
            rc.chan7_raw,
            rc.chan8_raw,
            rc.chan9_raw,
            rc.chan10_raw,
            rc.chan11_raw,
            rc.chan12_raw,
            rc.chan13_raw,
            rc.chan14_raw,
            rc.chan15_raw,
            rc.chan16_raw,
            rc.chan17_raw,
            rc.chan18_raw,
        ];
        let (raw_ev, cal_ev) = self.rc.on_channels(&raw, rc.rssi);
        let _ = self.event_tx.send(raw_ev);
        if let Some(ev) = cal_ev {
            let _ = self.event_tx.send(ev);
        }
    }
}

/// `COMMAND_ACK` that ends ArduCopter's CompassMot loop (any GCS COMMAND_ACK bumps its
/// `command_ack_counter`; this mirrors Mission Planner's "Finish").
pub fn compassmot_finish_msg(target: &VehicleIdentity) -> MavMessage {
    MavMessage::COMMAND_ACK(mavlink::dialects::ardupilotmega::COMMAND_ACK_DATA {
        command: MavCmd::MAV_CMD_PREFLIGHT_CALIBRATION,
        result: MavResult::MAV_RESULT_ACCEPTED,
        progress: 0,
        result_param2: 0,
        target_system: target.system_id,
        target_component: target.component_id,
    })
}

pub fn accelcal_vehicle_pos_msg(target: &VehicleIdentity, pos: u32) -> MavMessage {
    MavMessage::COMMAND_LONG(COMMAND_LONG_DATA {
        target_system: target.system_id,
        target_component: target.component_id,
        command: MavCmd::MAV_CMD_ACCELCAL_VEHICLE_POS,
        confirmation: 0,
        param1: pos as f32,
        param2: 0.0,
        param3: 0.0,
        param4: 0.0,
        param5: 0.0,
        param6: 0.0,
        param7: 0.0,
    })
}
