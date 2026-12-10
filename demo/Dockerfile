# Build from the repository root: docker build -f demo/Dockerfile -t vetted-demo .
FROM rust:1-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --manifest-path demo/Cargo.toml

FROM debian:trixie-slim
COPY --from=build /src/demo/target/release/vetted-sqlite-demo /usr/local/bin/vetted-demo
ENV ADDR=0.0.0.0:8080 DATABASE_PATH=/data/items.db
VOLUME /data
EXPOSE 8080
CMD ["vetted-demo"]
