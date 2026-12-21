FROM node:22-bookworm-slim AS seed
WORKDIR /src
COPY app.js export-check.js ./
ARG TARGET=linux
RUN node export-check.js /seed "$TARGET"

FROM rust:1.100.1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config libx11-dev libxkbcommon-dev libwayland-dev libudev-dev \
    libxrandr-dev libxi-dev libxcursor-dev libxinerama-dev libgl1-mesa-dev \
    && rm -rf /var/lib/apt/lists/*
ARG TARGET=linux
ENV CARGO_HOME=/opt/cargo WORKER_TARGET=$TARGET
RUN case "$TARGET" in \
  windows) apt-get update && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64 && rustup target add x86_64-pc-windows-gnu ;; \
  android) apt-get update && apt-get install -y --no-install-recommends openjdk-17-jdk-headless zip && rustup target add aarch64-linux-android ;; \
  linux) true ;; *) exit 2 ;; esac && rm -rf /var/lib/apt/lists/*
COPY --from=seed /seed /opt/seed
WORKDIR /opt/seed
RUN case "$TARGET" in windows) triple=x86_64-pc-windows-gnu ;; android) triple=aarch64-linux-android ;; *) triple=x86_64-unknown-linux-gnu ;; esac && cargo generate-lockfile && cargo fetch --locked --target x86_64-unknown-linux-gnu --target "$triple" \
    && chmod -R a+rX /opt/cargo /opt/seed
COPY worker/entrypoint.sh /usr/local/bin/rui-build
RUN chmod 755 /usr/local/bin/rui-build
WORKDIR /project
ENTRYPOINT ["/usr/local/bin/rui-build"]
