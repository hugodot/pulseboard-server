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
RUN useradd --system --home /data --shell /usr/sbin/nologin pulseboard
COPY --from=build /src/target/release/pulseboardserver /usr/local/bin/pulseboardserver
COPY deploy/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
RUN chmod 755 /usr/local/bin/docker-entrypoint.sh
WORKDIR /data

# Everything the server keeps lives under /data: mount a volume there.
# The entrypoint hands /data to the pulseboard user and runs the server as
# that user. (Admin commands run from a console are run as root.)
ENV PULSEBOARD_BIND=0.0.0.0:8080 \
    PULSEBOARD_DB=/data/pulseboard.db \
    PULSEBOARD_FIRMWARE_DIR=/data/firmware
EXPOSE 8080
ENTRYPOINT ["docker-entrypoint.sh"]
CMD ["pulseboardserver"]
