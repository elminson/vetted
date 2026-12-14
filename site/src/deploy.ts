export const deployCode = {
  build: `$ cargo build --release
# the server is now target/release/vetted-sqlite-demo`,
  profile: `[profile.release]
codegen-units = 1
lto = "thin"
strip = true`,
  env: `let addr = std::env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:18020".into());
let path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "items.db".into());`,
  dockerfile: `# Build from the repository root: docker build -f demo/Dockerfile -t vetted-demo .
FROM rust:1-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --manifest-path demo/Cargo.toml

FROM debian:trixie-slim
COPY --from=build /src/demo/target/release/vetted-sqlite-demo /usr/local/bin/vetted-demo
ENV ADDR=0.0.0.0:8080 DATABASE_PATH=/data/items.db
VOLUME /data
EXPOSE 8080
CMD ["vetted-demo"]`,
  local: `$ docker build -f demo/Dockerfile -t vetted-demo .
$ docker run --rm -p 8080:8080 -v "$PWD/data:/data" vetted-demo
$ curl localhost:8080/openapi.json`,
  ci: `- uses: docker/build-push-action@...
  with:
    file: demo/Dockerfile
    push: true
    tags: |
      ghcr.io/\${{ github.repository_owner }}/vetted-demo:latest
      ghcr.io/\${{ github.repository_owner }}/vetted-demo:\${{ github.sha }}`,
  vm: `$ gcloud compute instances create vetted-demo \\
    --machine-type=e2-micro --zone=us-central1-a \\
    --image-family=debian-13 --image-project=debian-cloud \\
    --boot-disk-size=30GB --boot-disk-type=pd-standard --tags=http-server
$ gcloud compute firewall-rules create allow-http \\
    --allow=tcp:80 --target-tags=http-server`,
  install: `$ curl -fsSL https://raw.githubusercontent.com/elminson/vetted/main/demo/deploy/install.sh \\
    | sudo sh -s -- "ssh-ed25519 AAAA... vetted-demo-deploy"`,
  key: `restrict,command="sudo /usr/bin/systemctl start vetted-demo-update.service" ssh-ed25519 AAAA...`,
  update: `docker pull -q "$IMAGE"
[ "$latest" = "$running" ] && exit 0      # same image: nothing to do
docker rm -f vetted-demo
docker run -d --name vetted-demo --restart unless-stopped \\
  -p 80:8080 -v /var/lib/vetted-demo:/data "$IMAGE"`,
  verify: `curl -fsS --retry 10 --retry-delay 3 --retry-all-errors \\
  "http://$HOST/openapi.json" -o /dev/null`,
  rollback: `$ docker rm -f vetted-demo
$ docker run -d --name vetted-demo --restart unless-stopped \\
    -p 80:8080 -v /var/lib/vetted-demo:/data ghcr.io/elminson/vetted-demo:<commit sha>`,
};

export const troubleshooting: [string, string][] = [
  ["Address already in use", "Another process holds the port. Pick a free one with ADDR."],
  ["Connection refused from outside", "The app listens on 127.0.0.1 inside the container. Set ADDR=0.0.0.0:8080."],
  ["GLIBC_2.xx not found", "The runtime image is older than the build image. Use the same Debian release in both stages."],
  ["Data gone after a redeploy", "The database was inside the container. Mount a volume at /data."],
  ["Container keeps restarting", "Read why with docker logs vetted-demo."],
];

export const flow = [
  "Push to main",
  "CI builds and pushes the image",
  "CI connects with the deploy key",
  "The server swaps the container",
  "CI checks the app answers",
];
