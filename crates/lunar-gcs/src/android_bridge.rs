//! Android JNI bridge for USB OTG serial ports (`LunarActivity`) and `TextToSpeech`.
//!
//! Desktop targets compile without this module.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use jni::objects::{GlobalRef, JByteArray, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use lunar_core::link::external_serial::{
    ExternalPortInfo, ExternalSerialPort, ExternalSerialProvider, set_external_serial_provider,
};
use serde::Deserialize;

const WRITE_TIMEOUT_MS: i32 = 1000;

/// Bridge kept for on-demand diagnostics (set once in [`register_android_bridges`]).
static DIAG_BRIDGE: OnceLock<Arc<JavaBridge>> = OnceLock::new();

#[derive(Deserialize)]
struct JavaUsbDiag {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    vid: Option<i32>,
    #[serde(default)]
    pid: Option<i32>,
    #[serde(default)]
    permission: Option<bool>,
    #[serde(default)]
    ifaces: Option<String>,
    #[serde(default)]
    driver: Option<String>,
    #[serde(default)]
    ports: Option<i32>,
    #[serde(default)]
    error: Option<String>,
}

fn call_string_method(bridge: &JavaBridge, method: &str) -> Result<String, String> {
    let mut env = bridge
        .vm
        .attach_current_thread()
        .map_err(|e| format!("JNI attach failed: {e}"))?;
    let res = env.with_local_frame(16, |env| -> jni::errors::Result<String> {
        let obj = env
            .call_method(
                bridge.activity.as_obj(),
                method,
                "()Ljava/lang/String;",
                &[],
            )?
            .l()?;
        if obj.is_null() {
            return Ok(String::new());
        }
        let jstr = JString::from(obj);
        let s = env.get_string(&jstr)?;
        Ok(String::from(s))
    });
    match res {
        Ok(s) => Ok(s),
        Err(err) => {
            clear_exception(&mut env);
            Err(format!("{method}: {err}"))
        }
    }
}

/// Human-readable lines describing every USB device Android sees, plus the last USB error.
/// Shown in the connection menu when no serial port is found, so a pilot can screenshot it.
pub fn usb_diagnostics() -> Vec<String> {
    let Some(bridge) = DIAG_BRIDGE.get() else {
        return vec!["USB: Java bridge unavailable".to_string()];
    };
    let mut lines = Vec::new();
    match call_string_method(bridge, "usbDiagJson") {
        Ok(json) => match serde_json::from_str::<Vec<JavaUsbDiag>>(&json) {
            Ok(items) if items.is_empty() => {
                lines.push("USB: Android reports no USB device (cable / OTG adapter?)".to_string());
            }
            Ok(items) => {
                for d in items {
                    if let Some(err) = d.error {
                        lines.push(format!("USB {}: {err}", d.name.unwrap_or_default()));
                        continue;
                    }
                    lines.push(format!(
                        "USB {:04X}:{:04X} if=[{}] perm={} driver={} ports={}",
                        d.vid.unwrap_or(0),
                        d.pid.unwrap_or(0),
                        d.ifaces.unwrap_or_default(),
                        d.permission.map_or("?", |p| if p { "yes" } else { "no" }),
                        d.driver.unwrap_or_else(|| "none".to_string()),
                        d.ports.unwrap_or(0),
                    ));
                }
            }
            Err(err) => lines.push(format!("USB: bad diag payload: {err}")),
        },
        Err(err) => lines.push(format!("USB: {err}")),
    }
    if let Ok(last) = call_string_method(bridge, "usbLastError")
        && !last.is_empty()
    {
        lines.push(format!("USB last error: {last}"));
    }
    lines
}

struct JavaBridge {
    vm: JavaVM,
    activity: GlobalRef,
}

impl JavaBridge {
    fn from_ndk_context() -> Result<Self, String> {
        let ctx = ndk_context::android_context();
        if ctx.vm().is_null() || ctx.context().is_null() {
            return Err("ndk_context VM or activity pointer is null".to_string());
        }

        #[allow(unsafe_code)]
        // SAFETY: `ndk_context::android_context()` returns the process-wide `JavaVM*`
        // initialized by `android-activity` before `android_main` is invoked.
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }
            .map_err(|e| format!("JavaVM::from_raw failed: {e}"))?;

        // The attach guard borrows `vm`; keep it in its own scope so `vm` can move below.
        let activity = {
            let mut env = vm
                .attach_current_thread()
                .map_err(|e| format!("attach_current_thread failed: {e}"))?;

            #[allow(unsafe_code)]
            // SAFETY: `ctx.context()` is the live `LunarActivity` jobject owned by
            // `android-activity`; we promote it to a `GlobalRef` so it stays valid across
            // threads and JNI frames.
            let activity_local = unsafe { JObject::from_raw(ctx.context().cast()) };
            env.new_global_ref(&activity_local).map_err(|e| {
                clear_exception(&mut env);
                format!("new_global_ref failed: {e}")
            })?
        };

        Ok(Self { vm, activity })
    }
}

fn clear_exception(env: &mut JNIEnv<'_>) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
    }
}

#[derive(Deserialize)]
struct JavaPortInfo {
    name: String,
    #[serde(default)]
    vid: Option<i32>,
    #[serde(default)]
    pid: Option<i32>,
    #[serde(default)]
    manufacturer: Option<String>,
    #[serde(default)]
    product: Option<String>,
}

struct AndroidUsbProvider {
    bridge: Arc<JavaBridge>,
}

impl ExternalSerialProvider for AndroidUsbProvider {
    fn list_ports(&self) -> Vec<ExternalPortInfo> {
        let mut env = match self.bridge.vm.attach_current_thread() {
            Ok(env) => env,
            Err(err) => {
                tracing::warn!(%err, "JNI attach_current_thread failed in usb list_ports");
                return Vec::new();
            }
        };

        let res = env.with_local_frame(16, |env| -> jni::errors::Result<String> {
            let obj = env
                .call_method(
                    self.bridge.activity.as_obj(),
                    "usbListJson",
                    "()Ljava/lang/String;",
                    &[],
                )?
                .l()?;
            if obj.is_null() {
                return Ok("[]".to_string());
            }
            let jstr = JString::from(obj);
            let s = env.get_string(&jstr)?;
            Ok(String::from(s))
        });

        let json = match res {
            Ok(s) => s,
            Err(err) => {
                clear_exception(&mut env);
                tracing::warn!(%err, "JNI usbListJson failed");
                return Vec::new();
            }
        };

        match serde_json::from_str::<Vec<JavaPortInfo>>(&json) {
            Ok(items) => items
                .into_iter()
                .map(|item| ExternalPortInfo {
                    name: item.name,
                    vid: item.vid.and_then(|v| u16::try_from(v).ok()),
                    pid: item.pid.and_then(|p| u16::try_from(p).ok()),
                    manufacturer: item.manufacturer,
                    product: item.product,
                })
                .collect(),
            Err(err) => {
                tracing::warn!(%err, "failed to parse usbListJson payload");
                Vec::new()
            }
        }
    }

    fn open(&self, port: &str, baud: u32) -> Result<Arc<dyn ExternalSerialPort>, String> {
        let mut env = self
            .bridge
            .vm
            .attach_current_thread()
            .map_err(|e| format!("JNI attach failed: {e}"))?;

        let baud_i32 = i32::try_from(baud).unwrap_or(115_200);
        let res = env.with_local_frame(16, |env| -> jni::errors::Result<(i32, String)> {
            let jname = env.new_string(port)?;
            let handle = env
                .call_method(
                    self.bridge.activity.as_obj(),
                    "usbOpen",
                    "(Ljava/lang/String;I)I",
                    &[JValue::Object(&*jname), JValue::Int(baud_i32)],
                )?
                .i()?;
            if handle > 0 {
                return Ok((handle, String::new()));
            }

            let detail = match env.call_method(
                self.bridge.activity.as_obj(),
                "usbLastError",
                "()Ljava/lang/String;",
                &[],
            ) {
                Ok(val) => match val.l() {
                    Ok(obj) if !obj.is_null() => {
                        let jstr = JString::from(obj);
                        env.get_string(&jstr).map(String::from).unwrap_or_default()
                    }
                    Ok(_) => String::new(),
                    Err(_) => {
                        clear_exception(env);
                        String::new()
                    }
                },
                Err(_) => {
                    clear_exception(env);
                    String::new()
                }
            };
            Ok((handle, detail))
        });

        let (handle, detail) = match res {
            Ok(pair) => pair,
            Err(err) => {
                clear_exception(&mut env);
                return Err(format!("JNI usbOpen failed: {err}"));
            }
        };

        if handle > 0 {
            return Ok(Arc::new(AndroidUsbPort {
                bridge: Arc::clone(&self.bridge),
                handle,
                leftover: Mutex::new(VecDeque::new()),
            }));
        }

        let msg = match handle {
            -1 => {
                lunar_core::lang::pick("USB aygıtı bulunamadı", "USB device not found").to_string()
            }
            -2 => lunar_core::lang::pick(
                "USB izni istendi; izin verip tekrar Bağlan'a basın",
                "USB permission requested; grant permission and press Connect again",
            )
            .to_string(),
            -3 => {
                lunar_core::lang::pick("USB seri sürücüsü bulunamadı", "No USB serial driver found")
                    .to_string()
            }
            _ => {
                let base = lunar_core::lang::pick("USB portu açılamadı", "Could not open USB port");
                if detail.is_empty() {
                    base.to_string()
                } else {
                    format!("{base}: {detail}")
                }
            }
        };
        Err(msg)
    }
}

struct AndroidUsbPort {
    bridge: Arc<JavaBridge>,
    handle: i32,
    leftover: Mutex<VecDeque<u8>>,
}

impl ExternalSerialPort for AndroidUsbPort {
    fn read(&self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }

        {
            let mut guard = self
                .leftover
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !guard.is_empty() {
                let n = guard.len().min(buf.len());
                for slot in &mut buf[..n] {
                    if let Some(b) = guard.pop_front() {
                        *slot = b;
                    }
                }
                return Ok(n);
            }
        }

        let mut env = self
            .bridge
            .vm
            .attach_current_thread_permanently()
            .map_err(|e| {
                io::Error::other(format!("JNI attach_current_thread_permanently failed: {e}"))
            })?;

        let timeout_ms = timeout.as_millis().clamp(1, i32::MAX as u128) as i32;
        let res = env.with_local_frame(16, |env| -> jni::errors::Result<Option<Vec<u8>>> {
            let obj = env
                .call_method(
                    self.bridge.activity.as_obj(),
                    "usbRead",
                    "(II)[B",
                    &[JValue::Int(self.handle), JValue::Int(timeout_ms)],
                )?
                .l()?;
            if obj.is_null() {
                return Ok(None);
            }
            let arr = JByteArray::from(obj);
            let bytes = env.convert_byte_array(&arr)?;
            Ok(Some(bytes))
        });

        let data = match res {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "USB port closed or read error",
                ));
            }
            Err(err) => {
                clear_exception(&mut env);
                return Err(io::Error::other(format!("JNI usbRead failed: {err}")));
            }
        };

        if data.is_empty() {
            return Ok(0);
        }

        let n = data.len().min(buf.len());
        buf[..n].copy_from_slice(&data[..n]);
        if n < data.len() {
            let mut guard = self
                .leftover
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.extend(&data[n..]);
        }
        Ok(n)
    }

    fn write_all(&self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }

        let mut env = self
            .bridge
            .vm
            .attach_current_thread_permanently()
            .map_err(|e| {
                io::Error::other(format!("JNI attach_current_thread_permanently failed: {e}"))
            })?;

        let res = env.with_local_frame(16, |env| -> jni::errors::Result<i32> {
            let jbytes = env.byte_array_from_slice(data)?;
            env.call_method(
                self.bridge.activity.as_obj(),
                "usbWrite",
                "(I[BI)I",
                &[
                    JValue::Int(self.handle),
                    JValue::Object(&*jbytes),
                    JValue::Int(WRITE_TIMEOUT_MS),
                ],
            )?
            .i()
        });

        match res {
            Ok(written) if written >= 0 => Ok(()),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "USB write failed",
            )),
            Err(err) => {
                clear_exception(&mut env);
                Err(io::Error::other(format!("JNI usbWrite failed: {err}")))
            }
        }
    }

    fn close(&self) {
        let mut env = match self.bridge.vm.attach_current_thread() {
            Ok(env) => env,
            Err(err) => {
                tracing::warn!(%err, handle = self.handle, "JNI attach failed in usbClose");
                return;
            }
        };

        let res = env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            env.call_method(
                self.bridge.activity.as_obj(),
                "usbClose",
                "(I)V",
                &[JValue::Int(self.handle)],
            )?
            .v()
        });
        if let Err(err) = res {
            clear_exception(&mut env);
            tracing::warn!(%err, handle = self.handle, "JNI usbClose failed");
        }
    }
}

/// Registers Android USB OTG serial and `TextToSpeech` backends from `android_main`.
pub fn register_android_bridges() {
    let bridge = match JavaBridge::from_ndk_context() {
        Ok(b) => Arc::new(b),
        Err(err) => {
            tracing::warn!(%err, "Android Java bridge unavailable");
            return;
        }
    };

    let _ = DIAG_BRIDGE.set(Arc::clone(&bridge));
    let provider = Arc::new(AndroidUsbProvider {
        bridge: Arc::clone(&bridge),
    });
    if !set_external_serial_provider(provider) {
        tracing::debug!("external serial provider already registered");
    }

    let speech_bridge = Arc::clone(&bridge);
    let registered = lunar_app::sound::set_speech_backend(Box::new(move |text, lang| {
        let mut env = speech_bridge
            .vm
            .attach_current_thread()
            .map_err(|e| format!("JNI attach failed: {e}"))?;

        let res = env.with_local_frame(8, |env| -> jni::errors::Result<bool> {
            let jtext = env.new_string(text)?;
            let jlang = env.new_string(lang)?;
            env.call_method(
                speech_bridge.activity.as_obj(),
                "speak",
                "(Ljava/lang/String;Ljava/lang/String;)Z",
                &[JValue::Object(&*jtext), JValue::Object(&*jlang)],
            )?
            .z()
        });

        match res {
            Ok(true) => Ok(()),
            Ok(false) => Err("Android TextToSpeech is not ready".to_string()),
            Err(err) => {
                clear_exception(&mut env);
                Err(format!("JNI speak failed: {err}"))
            }
        }
    }));
    if !registered {
        tracing::debug!("speech backend already registered");
    }
}
