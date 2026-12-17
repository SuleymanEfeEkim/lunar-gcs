package org.lunaruav.gcs;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.os.Build;
import android.os.Bundle;
import android.speech.tts.TextToSpeech;

import com.hoho.android.usbserial.driver.CdcAcmSerialDriver;
import com.hoho.android.usbserial.driver.UsbSerialDriver;
import com.hoho.android.usbserial.driver.UsbSerialPort;
import com.hoho.android.usbserial.driver.UsbSerialProber;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.Arrays;
import java.util.Locale;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

public class LunarActivity extends NativeActivity {
    private static final String ACTION_USB_PERMISSION = "org.lunaruav.gcs.USB_PERMISSION";

    private final ConcurrentHashMap<Integer, UsbSerialPort> openPorts = new ConcurrentHashMap<>();
    private final AtomicInteger nextHandle = new AtomicInteger(1);
    private final AtomicReference<String> lastError = new AtomicReference<>("");

    private final Object ttsLock = new Object();
    private volatile TextToSpeech tts;
    private volatile boolean ttsReady = false;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            tts = new TextToSpeech(getApplicationContext(), status -> {
                ttsReady = (status == TextToSpeech.SUCCESS);
            });
        } catch (Exception e) {
            ttsReady = false;
            lastError.set(errorMsg(e));
        }
    }

    @Override
    protected void onDestroy() {
        synchronized (ttsLock) {
            ttsReady = false;
            if (tts != null) {
                try {
                    tts.stop();
                    tts.shutdown();
                } catch (Exception ignored) {
                }
                tts = null;
            }
        }
        for (Integer handle : openPorts.keySet()) {
            usbClose(handle);
        }
        super.onDestroy();
    }

    private static String errorMsg(Exception e) {
        String msg = e.getMessage();
        if (msg == null || msg.isEmpty()) {
            return e.getClass().getSimpleName();
        }
        return e.getClass().getSimpleName() + ": " + msg;
    }

    private UsbSerialDriver probeDriver(UsbDevice device) {
        UsbSerialDriver driver = UsbSerialProber.getDefaultProber().probeDevice(device);
        if (driver != null) {
            return driver;
        }
        int count = device.getInterfaceCount();
        for (int i = 0; i < count; i++) {
            UsbInterface iface = device.getInterface(i);
            int cls = iface.getInterfaceClass();
            if (cls == UsbConstants.USB_CLASS_COMM || cls == UsbConstants.USB_CLASS_CDC_DATA) {
                return new CdcAcmSerialDriver(device);
            }
        }
        return null;
    }

    /** Name getters can throw SecurityException (Android 10+) before USB permission is granted. */
    private static String safeManufacturer(UsbDevice dev) {
        try {
            return dev.getManufacturerName();
        } catch (Exception e) {
            return null;
        }
    }

    private static String safeProduct(UsbDevice dev) {
        try {
            return dev.getProductName();
        } catch (Exception e) {
            return null;
        }
    }

    public String usbListJson() {
        JSONArray array = new JSONArray();
        try {
            UsbManager usbManager = (UsbManager) getSystemService(Context.USB_SERVICE);
            if (usbManager == null) {
                return "[]";
            }
            for (UsbDevice dev : usbManager.getDeviceList().values()) {
                // One bad device must not hide the others: handle each on its own.
                try {
                    if (probeDriver(dev) == null) {
                        continue;
                    }
                    JSONObject obj = new JSONObject();
                    obj.put("name", dev.getDeviceName());
                    obj.put("vid", dev.getVendorId());
                    obj.put("pid", dev.getProductId());
                    String manufacturer = safeManufacturer(dev);
                    String product = safeProduct(dev);
                    obj.put("manufacturer", manufacturer != null ? manufacturer : JSONObject.NULL);
                    obj.put("product", product != null ? product : JSONObject.NULL);
                    array.put(obj);
                } catch (Exception e) {
                    lastError.set(errorMsg(e));
                }
            }
        } catch (Exception e) {
            lastError.set(errorMsg(e));
        }
        return array.toString();
    }

    /** Every USB device Android reports, with what we make of it (shown when no port is found). */
    public String usbDiagJson() {
        JSONArray array = new JSONArray();
        try {
            UsbManager usbManager = (UsbManager) getSystemService(Context.USB_SERVICE);
            if (usbManager == null) {
                return "[{\"error\":\"UsbManager unavailable\"}]";
            }
            for (UsbDevice dev : usbManager.getDeviceList().values()) {
                JSONObject obj = new JSONObject();
                try {
                    obj.put("name", dev.getDeviceName());
                    obj.put("vid", dev.getVendorId());
                    obj.put("pid", dev.getProductId());
                    obj.put("permission", usbManager.hasPermission(dev));
                    StringBuilder classes = new StringBuilder();
                    for (int i = 0; i < dev.getInterfaceCount(); i++) {
                        if (i > 0) {
                            classes.append(",");
                        }
                        classes.append(dev.getInterface(i).getInterfaceClass());
                    }
                    obj.put("ifaces", classes.toString());
                    UsbSerialDriver driver = probeDriver(dev);
                    obj.put("driver", driver != null ? driver.getClass().getSimpleName() : JSONObject.NULL);
                    obj.put("ports", driver != null ? driver.getPorts().size() : 0);
                } catch (Exception e) {
                    try {
                        obj.put("error", errorMsg(e));
                    } catch (Exception ignored) {
                    }
                }
                array.put(obj);
            }
        } catch (Exception e) {
            lastError.set(errorMsg(e));
        }
        return array.toString();
    }

    public int usbOpen(String name, int baud) {
        try {
            lastError.set("");
            if (name == null || name.isEmpty()) {
                lastError.set("Empty USB device name");
                return -1;
            }
            UsbManager usbManager = (UsbManager) getSystemService(Context.USB_SERVICE);
            if (usbManager == null) {
                lastError.set("UsbManager unavailable");
                return -1;
            }
            UsbDevice device = usbManager.getDeviceList().get(name);
            if (device == null) {
                for (UsbDevice candidate : usbManager.getDeviceList().values()) {
                    if (name.equals(candidate.getDeviceName())) {
                        device = candidate;
                        break;
                    }
                }
            }
            if (device == null) {
                lastError.set("USB device not found: " + name);
                return -1;
            }

            UsbSerialDriver driver = probeDriver(device);
            if (driver == null || driver.getPorts().isEmpty()) {
                lastError.set("No serial driver for " + name);
                return -3;
            }

            if (!usbManager.hasPermission(device)) {
                int flags = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                        ? PendingIntent.FLAG_MUTABLE
                        : 0;
                Intent intent = new Intent(ACTION_USB_PERMISSION).setPackage(getPackageName());
                PendingIntent pi = PendingIntent.getBroadcast(this, 0, intent, flags);
                usbManager.requestPermission(device, pi);
                lastError.set("USB permission requested");
                return -2;
            }

            UsbDeviceConnection connection = usbManager.openDevice(device);
            if (connection == null) {
                lastError.set("UsbManager.openDevice returned null");
                return -4;
            }

            UsbSerialPort port = driver.getPorts().get(0);
            try {
                port.open(connection);
                port.setParameters(baud, 8, UsbSerialPort.STOPBITS_1, UsbSerialPort.PARITY_NONE);
                try {
                    port.setDTR(true);
                    port.setRTS(true);
                } catch (UnsupportedOperationException ignored) {
                }
            } catch (Exception e) {
                try {
                    port.close();
                } catch (Exception ignored) {
                }
                try {
                    connection.close();
                } catch (Exception ignored) {
                }
                lastError.set(errorMsg(e));
                return -4;
            }

            int handle = nextHandle.getAndIncrement();
            if (handle <= 0) {
                nextHandle.set(2);
                handle = 1;
            }
            openPorts.put(handle, port);
            return handle;
        } catch (Exception e) {
            lastError.set(errorMsg(e));
            return -4;
        }
    }

    public String usbLastError() {
        String err = lastError.get();
        return err != null ? err : "";
    }

    public byte[] usbRead(int h, int timeoutMs) {
        UsbSerialPort port = openPorts.get(h);
        if (port == null) {
            return null;
        }
        try {
            byte[] buf = new byte[4096];
            int n = port.read(buf, Math.max(1, timeoutMs));
            if (n <= 0) {
                return new byte[0];
            }
            return Arrays.copyOf(buf, n);
        } catch (Exception e) {
            lastError.set(errorMsg(e));
            return null;
        }
    }

    public int usbWrite(int h, byte[] data, int timeoutMs) {
        if (data == null) {
            return -1;
        }
        UsbSerialPort port = openPorts.get(h);
        if (port == null) {
            lastError.set("Port closed");
            return -1;
        }
        if (data.length == 0) {
            return 0;
        }
        try {
            port.write(data, Math.max(1, timeoutMs));
            return data.length;
        } catch (Exception e) {
            lastError.set(errorMsg(e));
            return -1;
        }
    }

    public void usbClose(int h) {
        UsbSerialPort port = openPorts.remove(h);
        if (port != null) {
            try {
                port.close();
            } catch (Exception e) {
                lastError.set(errorMsg(e));
            }
        }
    }

    public boolean speak(String text, String langTag) {
        if (text == null || text.isEmpty() || !ttsReady) {
            return false;
        }
        synchronized (ttsLock) {
            TextToSpeech engine = tts;
            if (engine == null || !ttsReady) {
                return false;
            }
            try {
                if (langTag != null && !langTag.isEmpty()) {
                    engine.setLanguage(Locale.forLanguageTag(langTag));
                }
                int res = engine.speak(
                        text,
                        TextToSpeech.QUEUE_ADD,
                        null,
                        "lunar-" + System.nanoTime()
                );
                return res == TextToSpeech.SUCCESS;
            } catch (Exception e) {
                lastError.set(errorMsg(e));
                return false;
            }
        }
    }
}
