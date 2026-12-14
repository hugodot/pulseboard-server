# Pulseboard server. See DEPLOY.md.
#
# Two stages: build with the Rust toolchain, run on a small Debian image.
# The fonts are baked into the binary and SQLite is compiled in, so the
# runtime image needs nothing but the binary.

FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY migrations ./migrations
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN useradd --system --home /data --shell /usr/sbin/nologin pulseboard \
    && mkdir -p /data/firmware \
    && chown -R pulseboard:pulseboard /data
COPY --from=build /src/target/release/pulseboardserver /usr/local/bin/pulseboardserver
USER pulseboard
WORKDIR /data

# Everything the server keeps lives under /data: mount a volume there.
ENV PULSEBOARD_BIND=0.0.0.0:8080 \
    PULSEBOARD_DB=/data/pulseboard.db \
    PULSEBOARD_FIRMWARE_DIR=/data/firmware \
    PULSEBOARD_ALLOW_REGISTRATION=0
EXPOSE 8080
CMD ["pulseboardserver"]
