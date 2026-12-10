#!/bin/sh
# Sets up a Debian VM to run the vetted demo and redeploy it when GitHub Actions connects with the deploy key.
# The key can only start the update; it gets no shell. Run as root:
#   curl -fsSL .../install.sh | sudo sh -s -- "ssh-ed25519 AAAA... vetted-demo-deploy"
set -eu
RAW=https://raw.githubusercontent.com/elminson/vetted/main/demo/deploy
KEY=${1:?usage: install.sh "<deploy public key>"}
DEPLOY_USER=vetted-deploy
UPDATE="/usr/bin/systemctl start vetted-demo-update.service"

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

if [ -f /etc/systemd/system/vetted-demo-update.timer ]; then
  systemctl disable --now vetted-demo-update.timer
  rm /etc/systemd/system/vetted-demo-update.timer
fi
systemctl daemon-reload

id -u "$DEPLOY_USER" >/dev/null 2>&1 || useradd --create-home --shell /bin/sh "$DEPLOY_USER"
home=$(getent passwd "$DEPLOY_USER" | cut -d: -f6)
install -d -m 700 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$home/.ssh"
printf 'restrict,command="sudo %s" %s\n' "$UPDATE" "$KEY" > "$home/.ssh/authorized_keys"
chown "$DEPLOY_USER:$DEPLOY_USER" "$home/.ssh/authorized_keys"
chmod 600 "$home/.ssh/authorized_keys"

printf '%s ALL=(root) NOPASSWD: %s\n' "$DEPLOY_USER" "$UPDATE" > /etc/sudoers.d/vetted-deploy
chmod 440 /etc/sudoers.d/vetted-deploy
visudo -cf /etc/sudoers.d/vetted-deploy >/dev/null

systemctl start vetted-demo-update.service
echo "ready: pushes to main now redeploy this VM"
