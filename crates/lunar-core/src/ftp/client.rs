//! Asynchronous MAVFTP client over a MAVLink [`LinkSender`] and incoming frame broadcast.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::Duration;

use mavlink::dialects::ardupilotmega::{FILE_TRANSFER_PROTOCOL_DATA, MavMessage};
use tokio::sync::{Notify, broadcast, watch};
use tokio::time::Instant;

use crate::connection::VehicleIdentity;
use crate::ftp::protocol::{
    Entry, FTP_DATA_MAX, FtpError, FtpErrorCode, FtpOpcode, FtpPacket, FtpProgress,
    parse_list_entries,
};
use crate::link::LinkSender;
use crate::logs::ChunkAssembler;

/// Per-request timeout before retrying with the same sequence number.
pub const FTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(1);

/// Maximum number of retries per MAVFTP request (using the same `seq`).
pub const FTP_MAX_RETRIES: u8 = 5;

/// Cancellation token for whole-operation cancellation of MAVFTP transfers.
#[derive(Debug, Clone, Default)]
pub struct FtpCancelToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

impl FtpCancelToken {
    /// Creates a new uncancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation of any operation observing this token.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Returns `true` if cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Waits until cancellation is requested.
    pub async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

/// Client for MAVLink File Transfer Protocol (`FILE_TRANSFER_PROTOCOL`, msg 110).
///
/// Serializes operations so only one FTP session runs at a time, retries timed-out
/// requests up to 5 times (1 s each, preserving `seq`), and always sends
/// `TerminateSession` when closing an open file session (including on error or cancel).
#[derive(Clone, Debug)]
pub struct FtpClient {
    sender: LinkSender,
    target: watch::Receiver<Option<VehicleIdentity>>,
    armed: watch::Receiver<bool>,
    rx_tx: broadcast::Sender<FILE_TRANSFER_PROTOCOL_DATA>,
    op_lock: Arc<tokio::sync::Mutex<()>>,
    seq: Arc<AtomicU16>,
}

impl FtpClient {
    /// Creates a new [`FtpClient`] bound to a connection's sender, target watch, armed watch,
    /// and incoming `FILE_TRANSFER_PROTOCOL` broadcast channel.
    pub fn new(
        sender: LinkSender,
        target: watch::Receiver<Option<VehicleIdentity>>,
        armed: watch::Receiver<bool>,
        rx_tx: broadcast::Sender<FILE_TRANSFER_PROTOCOL_DATA>,
    ) -> Self {
        Self {
            sender,
            target,
            armed,
            rx_tx,
            op_lock: Arc::new(tokio::sync::Mutex::new(())),
            seq: Arc::new(AtomicU16::new(0)),
        }
    }

    fn current_target(&self) -> Result<VehicleIdentity, FtpError> {
        self.target.borrow().clone().ok_or(FtpError::NoVehicle)
    }

    fn next_seq(&self) -> u16 {
        self.seq.fetch_add(1, Ordering::Relaxed)
    }

    /// Returns `true` if the connected vehicle is currently armed.
    pub fn is_armed(&self) -> bool {
        *self.armed.borrow()
    }

    fn ensure_disarmed(&self) -> Result<(), FtpError> {
        if *self.armed.borrow() {
            Err(FtpError::Armed)
        } else {
            Ok(())
        }
    }

    async fn acquire_op_lock(
        &self,
        cancel: &FtpCancelToken,
    ) -> Result<tokio::sync::MutexGuard<'_, ()>, FtpError> {
        if cancel.is_cancelled() {
            return Err(FtpError::Cancelled);
        }
        tokio::select! {
            guard = self.op_lock.lock() => Ok(guard),
            _ = cancel.cancelled() => Err(FtpError::Cancelled),
        }
    }

    async fn send_packet(&self, target: &VehicleIdentity, pkt: &FtpPacket) -> Result<(), FtpError> {
        let msg = MavMessage::FILE_TRANSFER_PROTOCOL(FILE_TRANSFER_PROTOCOL_DATA {
            target_network: 0,
            target_system: target.system_id,
            target_component: target.component_id,
            payload: pkt.encode(),
        });
        self.sender.send(&msg).await?;
        Ok(())
    }

    /// Sends a single MAVFTP request and waits for its matching `Ack`/`Nak` with 1 s timeout
    /// and up to 5 retries keeping the exact same `seq`.
    #[allow(clippy::too_many_arguments)]
    async fn request_one(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
        opcode: FtpOpcode,
        offset: u32,
        payload: &[u8],
        cancel: &FtpCancelToken,
    ) -> Result<FtpPacket, FtpError> {
        let seq = self.next_seq();
        let req = FtpPacket::request(seq, session, opcode, offset, payload);

        for attempt in 0..=FTP_MAX_RETRIES {
            if cancel.is_cancelled() {
                return Err(FtpError::Cancelled);
            }
            if attempt > 0 {
                tracing::debug!(?opcode, seq, attempt, "retrying MAVFTP request");
            }
            self.send_packet(target, &req).await?;
            let deadline = Instant::now() + FTP_REQUEST_TIMEOUT;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(FtpError::Cancelled);
                    }
                    _ = tokio::time::sleep_until(deadline) => {
                        break;
                    }
                    recv = rx.recv() => {
                        match recv {
                            Ok(raw) => {
                                let reply = FtpPacket::decode(&raw.payload);
                                if reply.req_opcode != opcode as u8 {
                                    continue;
                                }
                                if reply.seq != seq && reply.seq != seq.wrapping_add(1) {
                                    continue;
                                }
                                if reply.opcode == FtpOpcode::Ack as u8 {
                                    return Ok(reply);
                                }
                                if reply.opcode == FtpOpcode::Nak as u8 {
                                    let (code, errno) = reply.nak_error();
                                    return Err(FtpError::Nak(code, errno));
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => {
                                return Err(FtpError::LinkClosed);
                            }
                        }
                    }
                }
            }
        }

        Err(FtpError::Timeout)
    }

    /// Best-effort `TerminateSession` sent even after error or cancellation.
    async fn terminate_session(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
    ) {
        let seq = self.next_seq();
        let pkt = FtpPacket::request(seq, session, FtpOpcode::TerminateSession, 0, &[]);
        if let Err(err) = self.send_packet(target, &pkt).await {
            tracing::debug!(%err, session, "failed to send MAVFTP TerminateSession");
            return;
        }
        let deadline = Instant::now() + Duration::from_millis(400);
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(deadline) => break,
                recv = rx.recv() => {
                    match recv {
                        Ok(raw) => {
                            let reply = FtpPacket::decode(&raw.payload);
                            if reply.req_opcode == FtpOpcode::TerminateSession as u8
                                && (reply.seq == seq || reply.seq == seq.wrapping_add(1))
                            {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    }

    /// Lists entries in `path`, paging by offset until `Nak(Eof)`.
    pub async fn list(&self, path: &str, cancel: &FtpCancelToken) -> Result<Vec<Entry>, FtpError> {
        validate_path(path)?;
        let _guard = self.acquire_op_lock(cancel).await?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        let mut all = Vec::new();
        let mut offset: u32 = 0;

        loop {
            match self
                .request_one(
                    &target,
                    &mut rx,
                    0,
                    FtpOpcode::ListDirectory,
                    offset,
                    path.as_bytes(),
                    cancel,
                )
                .await
            {
                Ok(ack) => {
                    let (entries, count) = parse_list_entries(ack.payload_data());
                    if count == 0 {
                        break;
                    }
                    all.extend(entries);
                    offset = offset.saturating_add(count as u32);
                }
                Err(FtpError::Nak(FtpErrorCode::Eof, _)) => break,
                Err(err) => return Err(err),
            }
        }

        Ok(all)
    }

    /// Downloads `path` using `BurstReadFile` with gap detection and re-request of missing
    /// offsets, falling back to `ReadFile` if burst reads are NAKed.
    pub async fn read<F>(
        &self,
        path: &str,
        cancel: &FtpCancelToken,
        mut progress: F,
    ) -> Result<Vec<u8>, FtpError>
    where
        F: FnMut(FtpProgress),
    {
        validate_path(path)?;
        let _guard = self.acquire_op_lock(cancel).await?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        let open_ack = self
            .request_one(
                &target,
                &mut rx,
                0,
                FtpOpcode::OpenFileRO,
                0,
                path.as_bytes(),
                cancel,
            )
            .await?;

        let session = open_ack.session;
        let reported_size = if open_ack.payload_data().len() >= 4 {
            let d = open_ack.payload_data();
            u32::from_le_bytes([d[0], d[1], d[2], d[3]])
        } else {
            0
        };

        let res = if reported_size > 0 {
            self.read_known_size(
                &target,
                &mut rx,
                session,
                reported_size,
                cancel,
                &mut progress,
            )
            .await
        } else {
            self.read_unknown_size(&target, &mut rx, session, cancel, &mut progress)
                .await
        };

        self.terminate_session(&target, &mut rx, session).await;
        res
    }

    async fn read_known_size<F>(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
        total: u32,
        cancel: &FtpCancelToken,
        progress: &mut F,
    ) -> Result<Vec<u8>, FtpError>
    where
        F: FnMut(FtpProgress),
    {
        let mut assembler = ChunkAssembler::new(total as usize);
        let mut burst_supported = true;
        let mut actual_eof_limit: Option<usize> = None;

        progress(FtpProgress {
            done_bytes: 0,
            total_bytes: Some(u64::from(total)),
        });

        while !assembler.is_complete() {
            if cancel.is_cancelled() {
                return Err(FtpError::Cancelled);
            }

            let gaps = assembler.missing_gaps();
            let Some(&(gap_ofs, gap_len)) = gaps.first() else {
                break;
            };
            if let Some(limit) = actual_eof_limit
                && gap_ofs as usize >= limit
            {
                break;
            }

            let is_interior = u64::from(gap_ofs) + u64::from(gap_len) < u64::from(total);
            let use_read_file = !burst_supported || is_interior || gap_len <= FTP_DATA_MAX as u32;

            if use_read_file {
                let req_len = gap_len.min(FTP_DATA_MAX as u32) as u8;
                match self
                    .request_read_chunk(target, rx, session, gap_ofs, req_len, cancel)
                    .await
                {
                    Ok(ack) => {
                        let chunk = ack.payload_data();
                        if chunk.is_empty() {
                            actual_eof_limit = Some(gap_ofs as usize);
                            break;
                        }
                        assembler.add_chunk(gap_ofs as usize, chunk);
                        progress(FtpProgress {
                            done_bytes: assembler.received_bytes() as u64,
                            total_bytes: Some(u64::from(total)),
                        });
                    }
                    Err(FtpError::Nak(FtpErrorCode::Eof, _)) => {
                        actual_eof_limit = Some(gap_ofs as usize);
                        break;
                    }
                    Err(err) => return Err(err),
                }
            } else {
                match self
                    .run_burst_into_assembler(
                        target,
                        rx,
                        session,
                        gap_ofs,
                        total,
                        &mut assembler,
                        cancel,
                        progress,
                    )
                    .await
                {
                    Ok(BurstOutcome::BatchDone) => {}
                    Ok(BurstOutcome::HitEof(eof_ofs)) => {
                        actual_eof_limit = Some(eof_ofs as usize);
                    }
                    Ok(BurstOutcome::BurstNaked) => {
                        burst_supported = false;
                    }
                    Err(err) => return Err(err),
                }
            }
        }

        let out = match actual_eof_limit {
            Some(limit) if limit < assembler.data().len() => assembler.data()[..limit].to_vec(),
            _ => assembler.data().to_vec(),
        };
        Ok(out)
    }

    async fn read_unknown_size<F>(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
        cancel: &FtpCancelToken,
        progress: &mut F,
    ) -> Result<Vec<u8>, FtpError>
    where
        F: FnMut(FtpProgress),
    {
        let mut chunks: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        let mut next_offset: u32 = 0;
        let mut burst_supported = true;
        let mut hit_eof = false;

        while !hit_eof {
            if cancel.is_cancelled() {
                return Err(FtpError::Cancelled);
            }
            if burst_supported {
                let seq = self.next_seq();
                let req = FtpPacket::request(
                    seq,
                    session,
                    FtpOpcode::BurstReadFile,
                    next_offset,
                    &[0u8; 0],
                );
                // MAVFTP BurstReadFile specifies requested chunk size in `size` header field.
                let mut req_pkt = req;
                req_pkt.size = FTP_DATA_MAX as u8;

                let mut attempt = 0u8;
                loop {
                    if cancel.is_cancelled() {
                        return Err(FtpError::Cancelled);
                    }
                    self.send_packet(target, &req_pkt).await?;
                    let mut made_progress = false;
                    let mut batch_done = false;
                    let mut burst_naked = false;
                    let mut deadline = Instant::now() + FTP_REQUEST_TIMEOUT;

                    loop {
                        tokio::select! {
                            _ = cancel.cancelled() => return Err(FtpError::Cancelled),
                            _ = tokio::time::sleep_until(deadline) => break,
                            recv = rx.recv() => {
                                match recv {
                                    Ok(raw) => {
                                        let reply = FtpPacket::decode(&raw.payload);
                                        if reply.req_opcode != FtpOpcode::BurstReadFile as u8
                                            || reply.session != session
                                        {
                                            continue;
                                        }
                                        if reply.opcode == FtpOpcode::Ack as u8 {
                                            made_progress = true;
                                            deadline = Instant::now() + FTP_REQUEST_TIMEOUT;
                                            let data = reply.payload_data();
                                            if !data.is_empty() {
                                                let end = reply.offset.saturating_add(data.len() as u32);
                                                if end > next_offset {
                                                    next_offset = end;
                                                }
                                                chunks.insert(reply.offset, data.to_vec());
                                                let total_so_far: u64 = chunks.values().map(|v| v.len() as u64).sum();
                                                progress(FtpProgress {
                                                    done_bytes: total_so_far,
                                                    total_bytes: None,
                                                });
                                            }
                                            if reply.burst_complete == 1 {
                                                batch_done = true;
                                                break;
                                            }
                                        } else if reply.opcode == FtpOpcode::Nak as u8 {
                                            let (code, errno) = reply.nak_error();
                                            if code == FtpErrorCode::Eof {
                                                hit_eof = true;
                                                batch_done = true;
                                                break;
                                            } else if code == FtpErrorCode::InvalidSession {
                                                return Err(FtpError::Nak(code, errno));
                                            } else {
                                                burst_naked = true;
                                                batch_done = true;
                                                break;
                                            }
                                        }
                                    }
                                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                                    Err(broadcast::error::RecvError::Closed) => return Err(FtpError::LinkClosed),
                                }
                            }
                        }
                    }

                    if burst_naked {
                        burst_supported = false;
                        break;
                    }
                    if batch_done || made_progress {
                        break;
                    }
                    if attempt >= FTP_MAX_RETRIES {
                        return Err(FtpError::Timeout);
                    }
                    attempt += 1;
                }
            } else {
                match self
                    .request_read_chunk(
                        target,
                        rx,
                        session,
                        next_offset,
                        FTP_DATA_MAX as u8,
                        cancel,
                    )
                    .await
                {
                    Ok(ack) => {
                        let data = ack.payload_data();
                        if data.is_empty() {
                            hit_eof = true;
                        } else {
                            let end = next_offset.saturating_add(data.len() as u32);
                            chunks.insert(next_offset, data.to_vec());
                            next_offset = end;
                            let total_so_far: u64 = chunks.values().map(|v| v.len() as u64).sum();
                            progress(FtpProgress {
                                done_bytes: total_so_far,
                                total_bytes: None,
                            });
                        }
                    }
                    Err(FtpError::Nak(FtpErrorCode::Eof, _)) => {
                        hit_eof = true;
                    }
                    Err(err) => return Err(err),
                }
            }
        }

        if next_offset == 0 {
            return Ok(Vec::new());
        }

        let mut assembler = ChunkAssembler::new(next_offset as usize);
        for (ofs, data) in chunks {
            assembler.add_chunk(ofs as usize, &data);
        }
        for (gap_ofs, gap_len) in assembler.missing_gaps() {
            let mut cursor = gap_ofs;
            let end = gap_ofs + gap_len;
            while cursor < end {
                let req_len = (end - cursor).min(FTP_DATA_MAX as u32) as u8;
                match self
                    .request_read_chunk(target, rx, session, cursor, req_len, cancel)
                    .await
                {
                    Ok(ack) => {
                        let data = ack.payload_data();
                        if data.is_empty() {
                            break;
                        }
                        assembler.add_chunk(cursor as usize, data);
                        cursor = cursor.saturating_add(data.len() as u32);
                    }
                    Err(FtpError::Nak(FtpErrorCode::Eof, _)) => break,
                    Err(err) => return Err(err),
                }
            }
        }

        Ok(assembler.data().to_vec())
    }

    async fn request_read_chunk(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
        offset: u32,
        len: u8,
        cancel: &FtpCancelToken,
    ) -> Result<FtpPacket, FtpError> {
        let seq = self.next_seq();
        let mut req = FtpPacket::request(seq, session, FtpOpcode::ReadFile, offset, &[]);
        req.size = len;

        for attempt in 0..=FTP_MAX_RETRIES {
            if cancel.is_cancelled() {
                return Err(FtpError::Cancelled);
            }
            if attempt > 0 {
                tracing::debug!(seq, offset, attempt, "retrying MAVFTP ReadFile");
            }
            self.send_packet(target, &req).await?;
            let deadline = Instant::now() + FTP_REQUEST_TIMEOUT;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(FtpError::Cancelled),
                    _ = tokio::time::sleep_until(deadline) => break,
                    recv = rx.recv() => {
                        match recv {
                            Ok(raw) => {
                                let reply = FtpPacket::decode(&raw.payload);
                                if reply.req_opcode != FtpOpcode::ReadFile as u8
                                    || reply.session != session
                                {
                                    continue;
                                }
                                if reply.seq != seq && reply.seq != seq.wrapping_add(1) {
                                    continue;
                                }
                                if reply.opcode == FtpOpcode::Ack as u8 {
                                    return Ok(reply);
                                }
                                if reply.opcode == FtpOpcode::Nak as u8 {
                                    let (code, errno) = reply.nak_error();
                                    return Err(FtpError::Nak(code, errno));
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => return Err(FtpError::LinkClosed),
                        }
                    }
                }
            }
        }

        Err(FtpError::Timeout)
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_burst_into_assembler<F>(
        &self,
        target: &VehicleIdentity,
        rx: &mut broadcast::Receiver<FILE_TRANSFER_PROTOCOL_DATA>,
        session: u8,
        start_offset: u32,
        total: u32,
        assembler: &mut ChunkAssembler,
        cancel: &FtpCancelToken,
        progress: &mut F,
    ) -> Result<BurstOutcome, FtpError>
    where
        F: FnMut(FtpProgress),
    {
        let seq = self.next_seq();
        let mut req = FtpPacket::request(seq, session, FtpOpcode::BurstReadFile, start_offset, &[]);
        req.size = FTP_DATA_MAX as u8;

        for attempt in 0..=FTP_MAX_RETRIES {
            if cancel.is_cancelled() {
                return Err(FtpError::Cancelled);
            }
            if attempt > 0 {
                tracing::debug!(seq, start_offset, attempt, "retrying MAVFTP BurstReadFile");
            }
            self.send_packet(target, &req).await?;

            let mut made_progress = false;
            let mut deadline = Instant::now() + FTP_REQUEST_TIMEOUT;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(FtpError::Cancelled),
                    _ = tokio::time::sleep_until(deadline) => {
                        if made_progress {
                            return Ok(BurstOutcome::BatchDone);
                        }
                        break;
                    }
                    recv = rx.recv() => {
                        match recv {
                            Ok(raw) => {
                                let reply = FtpPacket::decode(&raw.payload);
                                if reply.req_opcode != FtpOpcode::BurstReadFile as u8
                                    || reply.session != session
                                {
                                    continue;
                                }
                                if reply.opcode == FtpOpcode::Ack as u8 {
                                    made_progress = true;
                                    deadline = Instant::now() + FTP_REQUEST_TIMEOUT;
                                    let chunk = reply.payload_data();
                                    if !chunk.is_empty() {
                                        assembler.add_chunk(reply.offset as usize, chunk);
                                        progress(FtpProgress {
                                            done_bytes: assembler.received_bytes() as u64,
                                            total_bytes: Some(u64::from(total)),
                                        });
                                    }
                                    if assembler.is_complete() || reply.burst_complete == 1 {
                                        return Ok(BurstOutcome::BatchDone);
                                    }
                                } else if reply.opcode == FtpOpcode::Nak as u8 {
                                    let (code, errno) = reply.nak_error();
                                    if code == FtpErrorCode::Eof {
                                        return Ok(BurstOutcome::HitEof(reply.offset));
                                    } else if code == FtpErrorCode::InvalidSession {
                                        return Err(FtpError::Nak(code, errno));
                                    } else {
                                        return Ok(BurstOutcome::BurstNaked);
                                    }
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(broadcast::error::RecvError::Closed) => return Err(FtpError::LinkClosed),
                        }
                    }
                }
            }
        }

        Err(FtpError::Timeout)
    }

    /// Creates/overwrites `path` on the vehicle and writes `data` in 239-byte chunks,
    /// always sending `TerminateSession` on completion, error, or cancellation.
    pub async fn write<F>(
        &self,
        path: &str,
        data: &[u8],
        cancel: &FtpCancelToken,
        mut progress: F,
    ) -> Result<(), FtpError>
    where
        F: FnMut(FtpProgress),
    {
        validate_path(path)?;
        self.ensure_disarmed()?;
        let _guard = self.acquire_op_lock(cancel).await?;
        self.ensure_disarmed()?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        let create_ack = self
            .request_one(
                &target,
                &mut rx,
                0,
                FtpOpcode::CreateFile,
                0,
                path.as_bytes(),
                cancel,
            )
            .await?;

        let session = create_ack.session;
        let total = data.len() as u64;
        progress(FtpProgress {
            done_bytes: 0,
            total_bytes: Some(total),
        });

        let write_res = async {
            let mut offset = 0usize;
            for chunk in data.chunks(FTP_DATA_MAX) {
                self.ensure_disarmed()?;
                self.request_one(
                    &target,
                    &mut rx,
                    session,
                    FtpOpcode::WriteFile,
                    offset as u32,
                    chunk,
                    cancel,
                )
                .await?;
                offset += chunk.len();
                progress(FtpProgress {
                    done_bytes: offset as u64,
                    total_bytes: Some(total),
                });
            }
            Ok::<(), FtpError>(())
        }
        .await;

        self.terminate_session(&target, &mut rx, session).await;
        write_res
    }

    /// Deletes a file on the vehicle (`RemoveFile`). Refused while armed.
    pub async fn remove(&self, path: &str, cancel: &FtpCancelToken) -> Result<(), FtpError> {
        validate_path(path)?;
        self.ensure_disarmed()?;
        let _guard = self.acquire_op_lock(cancel).await?;
        self.ensure_disarmed()?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        self.request_one(
            &target,
            &mut rx,
            0,
            FtpOpcode::RemoveFile,
            0,
            path.as_bytes(),
            cancel,
        )
        .await?;
        Ok(())
    }

    /// Creates a directory on the vehicle (`CreateDirectory`). Refused while armed.
    pub async fn mkdir(&self, path: &str, cancel: &FtpCancelToken) -> Result<(), FtpError> {
        validate_path(path)?;
        self.ensure_disarmed()?;
        let _guard = self.acquire_op_lock(cancel).await?;
        self.ensure_disarmed()?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        self.request_one(
            &target,
            &mut rx,
            0,
            FtpOpcode::CreateDirectory,
            0,
            path.as_bytes(),
            cancel,
        )
        .await?;
        Ok(())
    }

    /// Removes an empty directory on the vehicle (`RemoveDirectory`). Refused while armed.
    pub async fn rmdir(&self, path: &str, cancel: &FtpCancelToken) -> Result<(), FtpError> {
        validate_path(path)?;
        self.ensure_disarmed()?;
        let _guard = self.acquire_op_lock(cancel).await?;
        self.ensure_disarmed()?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        self.request_one(
            &target,
            &mut rx,
            0,
            FtpOpcode::RemoveDirectory,
            0,
            path.as_bytes(),
            cancel,
        )
        .await?;
        Ok(())
    }

    /// Renames `old_path` to `new_path` on the vehicle (`Rename`). Refused while armed.
    pub async fn rename(
        &self,
        old_path: &str,
        new_path: &str,
        cancel: &FtpCancelToken,
    ) -> Result<(), FtpError> {
        validate_path(old_path)?;
        validate_path(new_path)?;
        let total_len = old_path.len() + 1 + new_path.len();
        if total_len > FTP_DATA_MAX {
            return Err(FtpError::InvalidPath(format!("{old_path} -> {new_path}")));
        }
        self.ensure_disarmed()?;
        let _guard = self.acquire_op_lock(cancel).await?;
        self.ensure_disarmed()?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        let mut payload = Vec::with_capacity(total_len);
        payload.extend_from_slice(old_path.as_bytes());
        payload.push(0);
        payload.extend_from_slice(new_path.as_bytes());

        self.request_one(&target, &mut rx, 0, FtpOpcode::Rename, 0, &payload, cancel)
            .await?;
        Ok(())
    }

    /// Computes the ArduPilot/IEEE CRC32 of a file on the vehicle (`CalcFileCRC32`).
    pub async fn crc32(&self, path: &str, cancel: &FtpCancelToken) -> Result<u32, FtpError> {
        validate_path(path)?;
        let _guard = self.acquire_op_lock(cancel).await?;
        let target = self.current_target()?;
        let mut rx = self.rx_tx.subscribe();

        let ack = self
            .request_one(
                &target,
                &mut rx,
                0,
                FtpOpcode::CalcFileCRC32,
                0,
                path.as_bytes(),
                cancel,
            )
            .await?;

        let d = ack.payload_data();
        if d.len() < 4 {
            return Err(FtpError::Protocol(
                "CalcFileCRC32 reply shorter than 4 bytes".into(),
            ));
        }
        Ok(u32::from_le_bytes([d[0], d[1], d[2], d[3]]))
    }
}

enum BurstOutcome {
    BatchDone,
    HitEof(u32),
    BurstNaked,
}

fn validate_path(path: &str) -> Result<(), FtpError> {
    if path.is_empty() || path.len() > FTP_DATA_MAX || path.as_bytes().contains(&0) {
        return Err(FtpError::InvalidPath(path.to_string()));
    }
    Ok(())
}
