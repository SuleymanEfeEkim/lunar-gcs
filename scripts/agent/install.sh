#!/bin/sh
set -eu

# Lunar Agent + mavlink-router installer for Debian / Ubuntu / Raspberry Pi OS.
# Idempotent, POSIX sh, no remote script piping.

MAVLINK_ROUTER_REPO="https://github.com/mavlink-router/mavlink-router"
AGENT_BIN_DST="/usr/local/bin/lunar-agent"
AGENT_CFG_DIR="/etc/lunar-agent"
AGENT_CFG_FILE="${AGENT_CFG_DIR}/agent.toml"
AGENT_PLUGINS_DIR="/opt/lunar-agent/plugins"
AGENT_STATE_DIR="/var/lib/lunar-agent"
ROUTER_CFG_DIR="/etc/mavlink-router"
ROUTER_CFG_FILE="${ROUTER_CFG_DIR}/main.conf"
SYSTEMD_DIR="/etc/systemd/system"
AGENT_USER="lunar"

usage() {
    echo "Usage: $0 <path-to-lunar-agent-binary>" >&2
    exit 1
}

if [ "$#" -ne 1 ]; then
    usage
fi

AGENT_BIN_SRC="$1"

if [ "$(id -u)" -ne 0 ]; then
    echo "Error: must be run as root (try sudo $0 \"$AGENT_BIN_SRC\")." >&2
    exit 1
fi

if [ ! -f "$AGENT_BIN_SRC" ]; then
    echo "Error: lunar-agent binary not found at: $AGENT_BIN_SRC" >&2
    exit 1
fi

# 1. Create dedicated system user `lunar` if missing.
if ! id "$AGENT_USER" >/dev/null 2>&1; then
    if command -v useradd >/dev/null 2>&1; then
        useradd --system --no-create-home --shell /usr/sbin/nologin "$AGENT_USER"
    elif command -v adduser >/dev/null 2>&1; then
        adduser --system --group --no-create-home "$AGENT_USER"
    else
        echo "Error: neither useradd nor adduser is available." >&2
        exit 1
    fi
fi

if getent group dialout >/dev/null 2>&1; then
    if command -v usermod >/dev/null 2>&1; then
        usermod -a -G dialout "$AGENT_USER" || true
    fi
fi

# 2. Install mavlink-router if missing (apt if available, else print source URL).
if ! command -v mavlink-routerd >/dev/null 2>&1; then
    APT_HAS_ROUTER=0
    if command -v apt-get >/dev/null 2>&1 && command -v apt-cache >/dev/null 2>&1; then
        apt-get update -qq || true
        if apt-cache show mavlink-router >/dev/null 2>&1; then
            APT_HAS_ROUTER=1
        fi
    fi

    if [ "$APT_HAS_ROUTER" -eq 1 ]; then
        DEBIAN_FRONTEND=noninteractive apt-get install -y mavlink-router
    else
        echo "Note: mavlink-router package is not available via apt on this distribution."
        echo "Build and install it from source: ${MAVLINK_ROUTER_REPO}"
    fi
fi

# 3. Write /etc/mavlink-router/main.conf.
if [ -e /dev/serial0 ]; then
    SERIAL_DEV="/dev/serial0"
else
    SERIAL_DEV="/dev/ttyAMA0"
fi

mkdir -p "$ROUTER_CFG_DIR"
cat > "$ROUTER_CFG_FILE" <<EOF
[General]
TcpServerPort = 5760
ReportStats = false

[UartEndpoint flightcontroller]
Device = ${SERIAL_DEV}
Baud = 921600

[UdpEndpoint gcs]
Mode = Normal
Address = 255.255.255.255
Port = 14550

[UdpEndpoint lunar_agent]
Mode = Normal
Address = 127.0.0.1
Port = 14560
EOF

# 4. Install lunar-agent binary, directories, and default agent.toml.
install -m 0755 "$AGENT_BIN_SRC" "$AGENT_BIN_DST"

mkdir -p "$AGENT_CFG_DIR" "$AGENT_PLUGINS_DIR" "$AGENT_STATE_DIR"
chown -R "${AGENT_USER}:${AGENT_USER}" "$AGENT_CFG_DIR" "$AGENT_PLUGINS_DIR" "$AGENT_STATE_DIR"

if [ ! -f "$AGENT_CFG_FILE" ]; then
    cat > "$AGENT_CFG_FILE" <<EOF
mavlink = "udp:0.0.0.0:14560"
system_id = 1
control_bind = "0.0.0.0:5800"
plugins_dir = "${AGENT_PLUGINS_DIR}"
EOF
    chown "${AGENT_USER}:${AGENT_USER}" "$AGENT_CFG_FILE"
    chmod 0600 "$AGENT_CFG_FILE"
fi

# 5. Install systemd units.
if [ ! -f /lib/systemd/system/mavlink-router.service ] \
    && [ ! -f /usr/lib/systemd/system/mavlink-router.service ] \
    && [ ! -f "${SYSTEMD_DIR}/mavlink-router.service" ]; then
    ROUTER_EXEC="$(command -v mavlink-routerd || echo /usr/bin/mavlink-routerd)"
    cat > "${SYSTEMD_DIR}/mavlink-router.service" <<EOF
[Unit]
Description=MAVLink Router
After=network.target

[Service]
Type=simple
ExecStart=${ROUTER_EXEC} -c ${ROUTER_CFG_FILE}
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF
fi

cat > "${SYSTEMD_DIR}/lunar-agent.service" <<EOF
[Unit]
Description=LunarUAV Companion Agent
After=network.target mavlink-router.service
Wants=mavlink-router.service

[Service]
Type=simple
User=${AGENT_USER}
Group=${AGENT_USER}
Environment=HOME=${AGENT_STATE_DIR}
ExecStart=${AGENT_BIN_DST} --config ${AGENT_CFG_FILE}
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF

if command -v systemctl >/dev/null 2>&1 && [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    if command -v mavlink-routerd >/dev/null 2>&1; then
        systemctl enable mavlink-router.service || true
    fi
    systemctl enable lunar-agent.service || true
fi

echo "Lunar Agent installation complete."
echo "Next steps:"
echo "  1. Set control-channel password: sudo -u ${AGENT_USER} ${AGENT_BIN_DST} set-password --config ${AGENT_CFG_FILE}"
echo "  2. Start services: sudo systemctl restart mavlink-router.service lunar-agent.service"
