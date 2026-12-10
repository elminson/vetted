#!/bin/sh
# Runs the newest vetted demo image. Replaces the container only when the image changed; data in /var/lib/vetted-demo is kept.
set -eu
IMAGE=ghcr.io/elminson/vetted-demo:latest
NAME=vetted-demo

docker pull -q "$IMAGE" >/dev/null
latest=$(docker image inspect -f '{{.Id}}' "$IMAGE")
running=$(docker inspect -f '{{.Image}}' "$NAME" 2>/dev/null || true)
[ "$latest" = "$running" ] && exit 0

docker rm -f "$NAME" >/dev/null 2>&1 || true
docker run -d --name "$NAME" --restart unless-stopped -p 80:8080 -v /var/lib/vetted-demo:/data "$IMAGE" >/dev/null
docker image prune -f >/dev/null
echo "deployed $latest"
