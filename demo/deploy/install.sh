#!/bin/sh
# Sets up a Debian VM to run the vetted demo and follow new images on main every 5 minutes. Run as root.
set -eu
RAW=https://raw.githubusercontent.com/elminson/vetted/main/demo/deploy

command -v docker >/dev/null || { apt-get update && apt-get install -y docker.io; }
curl -fsSL "$RAW/update.sh" -o /usr/local/bin/vetted-demo-update
chmod 755 /usr/local/bin/vetted-demo-update

cat > /etc/systemd/system/vetted-demo-update.service <<'UNIT'
[Unit]
Description=Run the latest vetted demo image
After=docker.service
Requires=docker.service

[Service]
Type=oneshot
ExecStart=/usr/local/bin/vetted-demo-update
UNIT

cat > /etc/systemd/system/vetted-demo-update.timer <<'UNIT'
[Unit]
Description=Check for a new vetted demo image every 5 minutes

[Timer]
OnBootSec=1min
OnUnitActiveSec=5min

[Install]
WantedBy=timers.target
UNIT

systemctl daemon-reload
systemctl enable --now vetted-demo-update.timer
systemctl start vetted-demo-update.service
systemctl list-timers vetted-demo-update.timer --no-pager
