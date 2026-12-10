# vetted SQLite demo

An items API on vetted and SQLite: `GET /items`, `POST /items`, `GET /items/{id}`, `DELETE /items/{id}`, with docs at `/docs`.

## Run locally

```bash
cargo run --manifest-path demo/Cargo.toml
```

It listens on `127.0.0.1:18020` and stores data in `items.db`. Change either with the `ADDR` and `DATABASE_PATH` environment variables.

## Image

On every push to `main` that touches the demo or the library, CI builds an x86-64 image and publishes it to `ghcr.io/elminson/vetted-demo:latest`. After the first build, make the package public once in GitHub: profile → Packages → `vetted-demo` → Package settings → Change visibility. The server can then pull it without logging in.

To build it yourself:

```bash
docker build -f demo/Dockerfile -t vetted-demo .
```

## Deploy to a free Google Cloud e2-micro

The free tier covers one e2-micro VM in `us-west1`, `us-central1` or `us-east1`, with up to 30 GB of **standard** persistent disk. The default "balanced" disk is billed, so set the disk type. The SQLite file lives on that disk and survives restarts.

1. Create the VM and open port 80:

```bash
gcloud compute instances create vetted-demo \
  --zone=us-central1-a --machine-type=e2-micro \
  --image-family=debian-12 --image-project=debian-cloud \
  --boot-disk-size=30GB --boot-disk-type=pd-standard \
  --tags=vetted-demo
```

```bash
gcloud compute firewall-rules create vetted-demo-http --allow=tcp:80 --target-tags=vetted-demo
```

2. Make a deploy key, then install Docker and the app on the VM. The key can only start a redeploy; it cannot open a shell:

```bash
ssh-keygen -t ed25519 -N "" -C vetted-demo-deploy -f ~/.ssh/vetted-demo-deploy
```

```bash
gcloud compute ssh vetted-demo --zone=us-central1-a --command="curl -fsSL https://raw.githubusercontent.com/elminson/vetted/main/demo/deploy/install.sh | sudo sh -s -- '$(cat ~/.ssh/vetted-demo-deploy.pub)'"
```

Find the public IP, then open `http://<ip>/docs`:

```bash
gcloud compute instances describe vetted-demo --zone=us-central1-a --format="get(networkInterfaces[0].accessConfigs[0].natIP)"
```

3. Give GitHub the key and the VM's address. After this, every push to `main` that touches the demo or the library builds a new image and redeploys the VM. The data in `/var/lib/vetted-demo` stays:

```bash
gh secret set DEMO_SSH_KEY < ~/.ssh/vetted-demo-deploy
```

```bash
gh variable set DEMO_HOST --body 136.116.239.5
```

```bash
ssh-keyscan -t ed25519 136.116.239.5 2>/dev/null | gh variable set DEMO_KNOWN_HOSTS
```

Replace `136.116.239.5` with your VM's IP. If the IP changes, run the last two commands again with the new one.

Free-tier traffic is 1 GB of outbound data per month to North America. The public IP can change if the VM is stopped.
